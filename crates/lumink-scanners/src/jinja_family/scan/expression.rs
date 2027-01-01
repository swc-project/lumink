use super::*;
use memchr::{memchr2, memchr3};

// Only actual nesting consumes stack. At the limit, tokenize individual
// delimiters without opening any more frames.
const MAX_DEPTH: u8 = 32;

#[derive(Clone, Copy, PartialEq)]
enum Previous {
    Start,
    Comma,
    Name(Name),
    Value,
    Other,
}

impl Group {
    fn opening(lang: JinjaFamily, ch: u8, previous: Previous) -> Self {
        use Name::*;
        match (ch, previous) {
            (
                b'[',
                Previous::Value
                | Previous::Name(Variable | Member | Boolean | Null | Filter | Test),
            ) if lang == Twig => Self::Index,
            (b'[', _) => Self::List,
            (b'{', _) => Self::Map,
            (_, Previous::Name(Macro)) => Self::Parameters,
            (_, Previous::Name(Call | Filter | Test)) => Self::Arguments,
            _ => Self::Parens,
        }
    }

    fn closer(self) -> u8 {
        match self {
            Self::Map | Self::Interpolation => b'}',
            Self::List | Self::Index => b']',
            _ => b')',
        }
    }
}

impl<'s, S: Sink<Part<'s>>> Scanner<'s, '_, S> {
    pub(super) fn expression(
        &mut self,
        section: Section,
        tag: &str,
        group: Option<Group>,
        depth: u8,
    ) {
        let mut pending = match tag {
            "macro" if self.lang != Django => Some(Name::Macro),
            "block" | "endblock" if self.lang != Django => Some(Name::Block),
            "filter" => Some(Name::Filter),
            "apply" if self.lang == Twig => Some(Name::Filter),
            _ => None,
        };
        let mut last = Previous::Start;
        let mut ternary = 0usize;
        loop {
            self.at = self.spaces(self.at);
            let Some(&ch) = self.rest().first() else {
                return;
            };
            if group.is_some_and(|g| ch == g.closer()) || self.at_end(section) {
                return;
            }
            let requested = pending.take();
            let previous = std::mem::replace(&mut last, Previous::Other);
            match ch {
                b'\'' | b'"' => {
                    let path = previous == Previous::Start
                        && self.lang == Jinja
                        && matches!(tag, "include" | "extends" | "from" | "import");
                    let argument = requested == Some(Name::Argument);
                    self.quoted(section, ch, path, argument, depth);
                    last = Previous::Value;
                }
                b'r' if self.lang == Nunjucks && self.rest().starts_with(b"r/") => self.regex(),
                b'#' if self.lang == Twig => {
                    self.emit(Part::InlineComment, self.at + ascii::line_end(self.rest()));
                    last = previous;
                }
                b'0'..=b'9' => {
                    let end = code::number_end(self.bytes(), self.at, false);
                    let decimal = self.bytes()[self.at..end].contains(&b'.');
                    self.emit(Part::Number(decimal), end);
                    last = Previous::Value;
                }
                b'(' | b'[' | b'{' => {
                    let child = Group::opening(self.lang, ch, previous);
                    self.group(section, child, depth);
                    last = Previous::Value;
                }
                b'|' if self.lang == Django => self.django_filter(),
                b'|' => {
                    self.emit(Part::Pipe, self.at + 1);
                    pending = Some(Name::Filter);
                }
                b'.' if !self.rest().starts_with(b"..") => {
                    self.emit(Part::Dot, self.at + 1);
                    pending = Some(Name::Member);
                }
                b',' => {
                    self.emit(Part::Comma, self.at + 1);
                    last = Previous::Comma;
                }
                b'?' if self.lang == Twig
                    && !matches!(self.rest().get(1), Some(b'?' | b'.' | b':')) =>
                {
                    ternary += 1;
                    self.emit(Part::Operator("?"), self.at + 1);
                }
                b':' if ternary > 0 => {
                    ternary -= 1;
                    self.emit(Part::Operator(":"), self.at + 1);
                }
                b':' => {
                    self.emit(Part::Colon, self.at + 1);
                    if self.lang == Django {
                        pending = Some(Name::Argument);
                    }
                }
                b'=' if !matches!(self.rest().get(1), Some(b'=' | b'>')) => {
                    self.emit(Part::Assign, self.at + 1)
                }
                _ if self.is_name(self.at) => {
                    let end = code::ident_end(self.source, self.at, b"");
                    let word = &self.source[self.at..end];
                    let entry = matches!(previous, Previous::Start | Previous::Comma);
                    let role = self.role(tag, word, end, requested, group, entry);
                    let (role, last_byte) = self.phrase(word, role, end);
                    let role = self.name(role, last_byte);
                    if matches!(role, Name::Logical | Name::Comparison)
                        && (word == "is" || word == "not" && requested == Some(Name::Test))
                        && self.lang != Django
                    {
                        pending = Some(Name::Test);
                    }
                    last = Previous::Name(role);
                }
                _ => self.operator(),
            }
        }
    }

    fn is_name(&self, at: usize) -> bool {
        self.bytes().get(at).is_some_and(|&b| {
            b.is_ascii_alphabetic()
                || b == b'_'
                || !b.is_ascii() && self.source[at..].starts_with(unicode_ident::is_xid_start)
        })
    }

    fn group(&mut self, section: Section, group: Group, depth: u8) {
        if depth == MAX_DEPTH {
            self.emit(Part::Bracket(group, true), self.at + 1);
            return;
        }
        let outer = matches!(group, Group::List | Group::Map | Group::Parameters);
        let inner = matches!(group, Group::Arguments | Group::Parameters);
        if outer {
            self.sink.open(Part::Group(group), self.at);
        }
        let width = if group == Group::Interpolation { 2 } else { 1 };
        self.emit(Part::Bracket(group, true), self.at + width);
        if inner {
            self.sink.open(Part::Inside(group), self.at);
        }
        self.expression(section, "", Some(group), depth + 1);
        if inner {
            self.sink.close(self.at);
        }
        if self.rest().first() == Some(&group.closer()) {
            self.emit(Part::Bracket(group, false), self.at + 1);
        }
        if outer {
            self.sink.close(self.at);
        }
    }

    fn role(
        &self,
        tag: &str,
        word: &str,
        end: usize,
        requested: Option<Name>,
        group: Option<Group>,
        entry: bool,
    ) -> Name {
        use Name::*;
        if let Some(role) = requested {
            return if role == Test && word == "not" {
                Logical
            } else {
                role
            };
        }
        let next = self.bytes().get(self.spaces(end));
        if entry && group == Some(Group::Map) && next == Some(&b':') {
            return Key;
        }
        if entry && group == Some(Group::Parameters) {
            return Parameter;
        }
        match word {
            "true" | "false" if self.lang != Django => Boolean,
            "True" | "False" if self.lang != Twig => Boolean,
            "none" if self.lang != Django => Null,
            "None" if self.lang != Twig => Null,
            "null" if matches!(self.lang, Twig | Nunjucks) => Null,
            "and" | "or" | "not" => Logical,
            "in" if matches!(tag, "for" | "asyncEach" | "asyncAll") => ForIn,
            "is" | "in" | "matches" if self.lang == Twig => Comparison,
            "in" | "is" => Logical,
            "if" | "else" if matches!(self.lang, Jinja | Nunjucks) => Keyword,
            "by" | "trimmed" | "asvar" | "reversed" | "only" | "with" if self.lang == Django => {
                Keyword
            }
            "as" | "import" | "from" if !tag.is_empty() => Import,
            "recursive" | "scoped" | "required" if self.lang == Jinja && !tag.is_empty() => Keyword,
            "ignore" | "missing" | "with" | "without" | "context" | "only"
                if matches!(tag, "include" | "import" | "from" | "embed" | "with") =>
            {
                Attribute
            }
            _ if self.lang == Django && tag == "load" => Library,
            _ if next == Some(&b'(') && self.lang != Django => Call,
            _ if self.lang == Jinja
                && group == Some(Group::Arguments)
                && next == Some(&b'=')
                && self.bytes().get(self.spaces(end) + 1) != Some(&b'=') =>
            {
                Key
            }
            _ => Variable,
        }
    }

    // Django and Twig each capture a dotted identifier as one variable in
    // Zed, while TextMate places each path component in its own scope.
    fn name(&mut self, mut role: Name, end: usize) -> Name {
        if matches!(self.lang, Twig | Django)
            && matches!(role, Name::Variable | Name::Argument)
            && self.bytes().get(end) == Some(&b'.')
            && self.is_name(end + 1)
        {
            let mut last = end;
            while self.bytes().get(last) == Some(&b'.') && self.is_name(last + 1) {
                last = code::ident_end(self.source, last + 1, b"");
            }
            if self.lang == Twig && self.bytes().get(self.spaces(last)) == Some(&b'(') {
                role = Name::Call;
            }
            self.sink.token(Part::Path(role), self.at..last);
            self.emit(Part::Segment(role), end);
            while self.at < last {
                self.emit(Part::PathDot, self.at + 1);
                self.emit(
                    Part::Segment(Name::Member),
                    code::ident_end(self.source, self.at, b""),
                );
            }
        } else {
            self.emit(Part::Name(role, &self.source[self.at..end]), end);
        }
        role
    }

    fn django_filter(&mut self) {
        let start = self.spaces(self.at + 1);
        let end = code::ident_end(self.source, start, b"");
        self.sink.token(Part::Filter, self.at..end);
        self.emit(Part::Pipe, self.at + 1);
        self.at = start;
        if start < end {
            self.name(Name::Filter, end);
        }
    }

    // Compound tests and operators are single terms even when separated by
    // whitespace. Never steal words from a dotted path or a filter name.
    fn phrase(&self, word: &str, role: Name, end: usize) -> (Name, usize) {
        let (expected, combined) = match (self.lang, role, word) {
            (Twig, Name::Comparison, "is") => ("not", Name::Comparison),
            (Twig, Name::Logical, "not") => ("in", Name::Comparison),
            (Twig, Name::Variable, "starts" | "ends") => ("with", Name::Comparison),
            (Twig, Name::Test, "same") => ("as", Name::Test),
            (Twig, Name::Test, "divisible") => ("by", Name::Test),
            (Twig, Name::Variable, "b") if self.bytes().get(end) == Some(&b'-') => {
                let last = code::ident_end(self.source, end + 1, b"");
                return match &self.source[end + 1..last] {
                    "and" | "or" | "xor" => (Name::Bitwise, last),
                    _ => (role, end),
                };
            }
            (Twig, Name::Attribute, "ignore") => ("missing", Name::Attribute),
            (Jinja, Name::Attribute, "with" | "without") => ("context", Name::Attribute),
            _ => return (role, end),
        };
        let second = self.spaces(end);
        let last = second + expected.len();
        if second > end
            && self.bytes()[second..].starts_with(expected.as_bytes())
            && code::ident_end(self.source, last, b"") == last
        {
            (combined, last)
        } else {
            (role, end)
        }
    }

    fn operator(&mut self) {
        let width = match self.rest() {
            [b'<', b'=', b'>', ..] | [b'=' | b'!', b'=', b'=', ..]
                if matches!(self.lang, Twig | Nunjucks) =>
            {
                3
            }
            [b'?', b'?' | b':' | b'.', ..] | [b'=', b'>', ..] | [b'.', b'.', ..]
                if self.lang == Twig =>
            {
                2
            }
            [b'=' | b'!' | b'<' | b'>', b'=', ..] | [b'*', b'*', ..] | [b'/', b'/', ..] => 2,
            [
                b'+' | b'-' | b'/' | b'*' | b'%' | b'<' | b'>' | b'~' | b'?' | b'!',
                ..,
            ] => 1,
            _ => {
                self.at = ascii::next_char(self.source, self.at);
                return;
            }
        };
        let end = self.at + width;
        self.emit(Part::Operator(&self.source[self.at..end]), end);
    }

    fn quoted(&mut self, section: Section, quote: u8, path: bool, argument: bool, depth: u8) {
        let interpolate = self.lang == Twig && quote == b'"' && depth < MAX_DEPTH;
        if path {
            self.sink.open(Part::TemplateName, self.at);
        }
        let outer = if argument {
            Part::ArgumentString(quote)
        } else {
            Part::String(quote)
        };
        self.sink.open(outer, self.at);
        self.emit(Part::Quote(true), self.at + 1);
        if argument {
            self.sink.open(Part::QuotedArgument, self.at);
        }
        while let Some(delta) = if interpolate {
            memchr3(quote, b'\\', b'#', self.rest())
        } else {
            memchr2(quote, b'\\', self.rest())
        } {
            self.at += delta;
            if self.bytes()[self.at] == quote {
                break;
            }
            if self.bytes()[self.at] == b'\\' {
                self.escape();
            } else if self.rest().starts_with(b"#{") {
                self.group(section, Group::Interpolation, depth);
            } else {
                self.at += 1;
            }
        }
        if self.rest().first() != Some(&quote) {
            self.at = self.source.len();
        }
        if argument {
            self.sink.close(self.at);
        }
        if self.at < self.source.len() {
            self.emit(Part::Quote(false), self.at + 1);
        }
        self.sink.close(self.at);
        if path {
            self.sink.close(self.at);
        }
    }

    fn escape(&mut self) {
        let bytes = self.rest();
        let len = match bytes.get(1) {
            Some(b'x') => 2,
            Some(b'u') => 4,
            Some(b'U') => 8,
            _ => 0,
        };
        let end = if self.lang == Jinja
            && len != 0
            && bytes
                .get(2..2 + len)
                .is_some_and(|v| v.iter().all(u8::is_ascii_hexdigit))
        {
            self.at + 2 + len
        } else {
            ascii::next_char(self.source, self.at + 1)
        };
        self.emit(Part::Escape(&self.source[self.at..end]), end);
    }

    fn regex(&mut self) {
        self.sink.open(Part::Regex, self.at);
        self.emit(Part::Quote(true), self.at + 2);
        let mut class = false;
        while let Some(&ch) = self.rest().first() {
            match ch {
                b'\\' => self.escape(),
                b'/' if !class => {
                    let mut end = self.at + 1;
                    while matches!(self.bytes().get(end), Some(b'g' | b'i' | b'm' | b'y')) {
                        end += 1;
                    }
                    self.emit(Part::Quote(false), end);
                    break;
                }
                b'[' | b']' => {
                    class = ch == b'[';
                    self.at += 1;
                }
                _ => self.at += 1,
            }
        }
        self.sink.close(self.at);
    }
}
