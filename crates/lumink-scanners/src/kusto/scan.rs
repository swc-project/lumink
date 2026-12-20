//! Track the next name, pending join and depth of the current projection list.
//! Nesting never recurses, including inside dynamic objects and subqueries.

use memchr::{memchr3, memmem};

use super::{Kusto, Literal, Part, words};
use crate::{ascii, code, projection::Sink};

#[derive(Clone, Copy, PartialEq)]
enum Position {
    Start,
    Stage,
    Binding,
    BoundName,
    Value,
    Member,
    Project,
    Chart,
    Expression,
    AfterParen,
}

pub(super) fn scan(_: Kusto, source: &str, sink: &mut impl Sink<Part>) {
    let mut scanner = Scanner {
        source,
        bytes: source.as_bytes(),
        at: usize::from(source.starts_with('\u{feff}')) * '\u{feff}'.len_utf8(),
        sink,
        position: Position::Start,
        depth: 0,
        project: None,
        join: false,
    };
    while scanner.at < source.len() {
        let start = scanner.at;
        scanner.next();
        debug_assert!(scanner.at > start);
    }
}

struct Scanner<'s, 'out, S> {
    source: &'s str,
    bytes: &'s [u8],
    at: usize,
    sink: &'out mut S,
    position: Position,
    depth: usize,
    project: Option<usize>,
    join: bool,
}

impl<S: Sink<Part>> Scanner<'_, '_, S> {
    fn emit(&mut self, part: Part, end: usize) {
        self.sink.token(part, self.at..end);
        self.at = end;
    }

    fn next(&mut self) {
        let start = self.at;
        let rest = &self.bytes[start..];
        let first = rest[0];
        if first.is_ascii_whitespace() {
            self.at = self.skip_space(start + 1);
            if self.bytes.get(self.at) == Some(&b'.')
                && memchr::memchr2(b'\r', b'\n', &self.bytes[start..self.at]).is_some()
            {
                self.position = Position::Start;
            }
            return;
        }
        if rest.starts_with(b"//") {
            self.emit(Part::Comment, start + ascii::line_end(rest));
            return;
        }
        let position = std::mem::replace(&mut self.position, Position::Expression);
        match first {
            b'|' => {
                self.position = Position::Stage;
                self.project = None;
                self.join = false;
                self.emit(Part::Symbol, start + 1);
            }
            b';' => {
                self.position = Position::Start;
                self.project = None;
                self.join = false;
                self.emit(Part::Delimiter, start + 1);
            }
            b',' | b':' => {
                if first == b',' && self.project == Some(self.depth) {
                    self.position = Position::Project;
                }
                self.emit(Part::Delimiter, start + 1);
            }
            b'{' if position != Position::AfterParen && self.client_parameter() => {}
            b'(' | b'[' | b'{' => {
                if first == b'(' && self.join {
                    self.join = false;
                    self.position = Position::Start;
                }
                self.depth += 1;
                self.emit(Part::Bracket, start + 1);
            }
            b')' | b']' | b'}' => {
                if self.project == Some(self.depth) {
                    self.project = None;
                }
                self.depth = self.depth.saturating_sub(1);
                if first == b')' {
                    self.position = Position::AfterParen;
                }
                self.emit(Part::Bracket, start + 1);
            }
            b'h' | b'H' | b'@' | b'"' | b'\'' | b'~' | b'`' if self.string() => {}
            b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F' if raw_guid(rest) => {
                self.emit(Part::Guid, start + 36);
            }
            b'0'..=b'9' => self.number(),
            b'.' if rest.get(1).is_some_and(u8::is_ascii_digit) => self.number(),
            b'.' if rest.starts_with(b"..") => self.emit(Part::Symbol, start + 2),
            b'.' if position == Position::Start
                && rest.get(1).is_some_and(u8::is_ascii_alphabetic) =>
            {
                let end = code::ident_end(self.source, start + 1, b"-");
                self.sink.token(Part::Command, start..end);
                self.at += 1;
                self.emit(Part::Directive, end);
            }
            b'.' => {
                self.position = Position::Member;
                self.emit(Part::Delimiter, start + 1);
            }
            b'!' if self.negation() => {}
            b'=' | b'!' | b'<' | b'>' => {
                let size = match rest.get(..2) {
                    Some(b"==" | b"!=" | b"<=" | b">=" | b"=~" | b"!~" | b"<>" | b"<|" | b"=>") => {
                        2
                    }
                    _ => 1,
                };
                if position == Position::BoundName && first == b'=' && size == 1 {
                    self.position = Position::Value;
                }
                self.emit(Part::Symbol, start + size);
            }
            b'+' | b'-' | b'*' | b'/' | b'%' => self.emit(Part::Symbol, start + 1),
            b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'$' => self.word(position),
            _ if !first.is_ascii()
                && self.source[start..].starts_with(unicode_ident::is_xid_start) =>
            {
                self.word(position);
            }
            _ => self.at = ascii::next_char(self.source, start),
        }
    }

    fn skip_space(&self, mut at: usize) -> usize {
        while self.bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
        at
    }

    fn word(&mut self, position: Position) {
        let start = self.at;
        let first_end = code::ident_end(
            self.source,
            start + usize::from(self.bytes[start] == b'$'),
            b"",
        );
        let end = self.phrase_end(first_end);
        let word = &self.source[start..end];
        let next = self.skip_space(end);
        let suffix = &self.bytes[next..];
        let keyword = words::keyword(word);

        let role = if position == Position::Binding {
            self.position = Position::BoundName;
            if self.is_lambda(next) {
                Part::Lambda
            } else {
                Part::Name
            }
        } else if position == Position::Member && !suffix.starts_with(b"(") {
            Part::Property
        } else if position == Position::Chart && word != "with" {
            Part::Chart
        } else if suffix.starts_with(b":") {
            Part::Parameter
        } else if word == "matches regex" {
            self.sink.token(Part::Symbol, start..end);
            self.emit(Part::OperatorText, first_end);
            self.at += 1;
            self.emit(Part::OperatorText, end);
            return;
        } else if words::operator(word) {
            Part::WordOperator
        } else if first_end < end && self.bytes[first_end] == b'-' {
            Part::Tabular
        } else if suffix.starts_with(b"=") && !matches!(suffix.get(1), Some(b'=' | b'~' | b'>')) {
            match keyword {
                Some(Part::Option) => Part::Option,
                _ => Part::Property,
            }
        } else if let Some(literal) = words::scalar(word) {
            if self.bytes.get(end) == Some(&b'(') {
                self.typed_literal(end, literal);
                return;
            }
            Part::Type
        } else if position == Position::Stage {
            keyword.unwrap_or(Part::Name)
        } else if suffix.starts_with(b"(")
            && !matches!(
                keyword,
                Some(Part::Option | Part::Flavor | Part::Statement | Part::Type)
            )
        {
            words::call(word)
        } else if position == Position::Project
            && !matches!(keyword, Some(Part::Boolean | Part::Null))
            && (matches!(
                suffix.first(),
                None | Some(b',' | b'|' | b';' | b')' | b'}')
            ) || suffix.starts_with(b"//"))
        {
            Part::Property
        } else if let Some(keyword) = keyword {
            keyword
        } else if position == Position::Start
            || (position == Position::Value && suffix.starts_with(b"|"))
        {
            Part::Table
        } else {
            Part::Name
        };

        match (role, word) {
            (Part::Statement, "let") => self.position = Position::Binding,
            (Part::Tabular, "render") => self.position = Position::Chart,
            (Part::Tabular, "join" | "lookup") => self.join = true,
            (Part::Option, "on") => self.join = false,
            (
                Part::Tabular,
                "project" | "project-away" | "project-keep" | "project-rename" | "project-reorder",
            ) => {
                self.position = Position::Project;
                self.project = Some(self.depth);
            }
            _ => {}
        }
        self.emit(role, end);
    }

    // Probe at most two more words. Never rescan an arbitrary chain of minus
    // operators when a candidate turns out to be a subtraction.
    fn phrase_end(&self, end: usize) -> usize {
        let source = self.source;
        let word = &source[self.at..end];
        match self.bytes.get(end) {
            Some(b'-') => {
                let mut candidate = end;
                for _ in 0..2 {
                    candidate = code::ident_end(source, candidate + 1, b"");
                    if words::compound(&source[self.at..candidate]) {
                        return candidate;
                    }
                    if self.bytes.get(candidate) != Some(&b'-') {
                        break;
                    }
                }
            }
            Some(b'.') if word == "hint" => {
                let end = code::ident_end(source, end + 1, b"");
                if words::keyword(&source[self.at..end]).is_some() {
                    return end;
                }
            }
            Some(b' ') if matches!(word, "matches" | "nulls") => {
                let end = code::ident_end(source, end + 1, b"");
                if matches!(
                    &source[self.at..end],
                    "matches regex" | "nulls first" | "nulls last"
                ) {
                    return end;
                }
            }
            Some(b'~') if word == "in" => return end + 1,
            _ => {}
        }
        end
    }

    fn negation(&mut self) -> bool {
        let mut end = code::ident_end(self.source, self.at + 1, b"");
        if &self.source[self.at..end] == "!in" && self.bytes.get(end) == Some(&b'~') {
            end += 1;
        }
        if words::operator(&self.source[self.at..end]) {
            self.emit(Part::WordOperator, end);
            return true;
        }
        false
    }

    // A grouped expression after '=' need not declare a function. Check
    // just the first typed parameter or an empty list followed by a body.
    fn is_lambda(&self, assign: usize) -> bool {
        if self.bytes.get(assign) != Some(&b'=') {
            return false;
        }
        let open = self.skip_space(assign + 1);
        if self.bytes.get(open) != Some(&b'(') {
            return false;
        }
        let name = self.skip_space(open + 1);
        if self.bytes.get(name) == Some(&b')') {
            return self.bytes.get(self.skip_space(name + 1)) == Some(&b'{');
        }
        let end = code::ident_end(self.source, name, b"");
        end > name && self.bytes.get(self.skip_space(end)) == Some(&b':')
    }

    // Only {name} and {name[index]} are client placeholders. A wildcard
    // brace match in TextMate would swallow JSON objects and function bodies.
    fn client_parameter(&mut self) -> bool {
        let name = self.at + 1;
        let mut end = code::ident_end(self.source, name, b"");
        if self.bytes[name..end].iter().all(u8::is_ascii_digit) {
            return false;
        }
        if self.bytes.get(end) == Some(&b'[') {
            let start = end + 1 + usize::from(self.bytes.get(end + 1) == Some(&b'-'));
            end = code::digits(self.bytes, start, 10);
            if end == start || self.bytes.get(end) != Some(&b']') {
                return false;
            }
            end += 1;
        }
        if self.bytes.get(end) != Some(&b'}') {
            return false;
        }
        self.emit(Part::ClientParameter, end + 1);
        true
    }

    fn string(&mut self) -> bool {
        let mut quote = self.at + usize::from(matches!(self.bytes[self.at], b'h' | b'H'));
        let verbatim = self.bytes.get(quote) == Some(&b'@');
        quote += usize::from(verbatim);
        let Some(&mark) = self.bytes.get(quote) else {
            return false;
        };
        let end = match mark {
            b'\'' | b'"' if verbatim => {
                let mut pos = quote + 1;
                while let Some(&byte) = self.bytes.get(pos) {
                    match byte {
                        b'\n' | b'\r' => break,
                        b if b == mark && self.bytes.get(pos + 1) == Some(&mark) => pos += 2,
                        b if b == mark => {
                            pos += 1;
                            break;
                        }
                        _ => pos += 1,
                    }
                }
                pos
            }
            b'\'' | b'"' => code::quoted_end(self.source, quote),
            b'~' | b'`' if self.bytes[quote..].starts_with(&[mark; 3]) => {
                let start = quote + 3;
                memmem::find(&self.bytes[start..], &[mark; 3])
                    .map_or(self.bytes.len(), |n| start + n + 3)
            }
            _ => return false,
        };
        self.emit(Part::String(mark), end);
        true
    }

    fn number(&mut self) {
        let start = self.at;
        let end = code::number_end(self.bytes, start, false);
        let tail = code::ident_end(self.source, end, b"");
        if tail == end {
            self.emit(Part::Number, end);
        } else if words::unit(&self.source[end..tail]) {
            self.sink.token(Part::Literal(Literal::Span), start..tail);
            self.emit(Part::Magnitude, end);
            self.emit(Part::Unit, tail);
        } else {
            // KQL permits names starting with digits, such as 3dayAvg.
            self.emit(Part::Name, tail);
        }
    }

    fn typed_literal(&mut self, name_end: usize, literal: Literal) {
        let start = name_end + 1;
        let body_end = memchr3(b')', b'\n', b'\r', &self.bytes[start..])
            .map_or(self.bytes.len(), |len| start + len);
        let end = body_end + usize::from(self.bytes.get(body_end) == Some(&b')'));
        self.sink.token(Part::Literal(literal), self.at..end);
        self.emit(Part::TypeName, name_end);
        self.at = start;
        if matches!(literal, Literal::Guid) && raw_guid(&self.bytes[start..body_end]) {
            self.emit(Part::Value, start + 36);
        }
        while self.at < body_end {
            let byte = self.bytes[self.at];
            if byte.is_ascii_digit() && !matches!(literal, Literal::Guid) {
                self.emit(
                    Part::Magnitude,
                    code::number_end(&self.bytes[..body_end], self.at, false),
                );
            } else if byte.is_ascii_alphanumeric() || byte == b'_' {
                let next = self.at + ascii::word_len(&self.bytes[self.at..body_end]);
                let word = &self.source[self.at..next];
                if word == "null" || matches!(literal, Literal::Bool | Literal::Guid) {
                    self.emit(Part::Value, next);
                } else if matches!(literal, Literal::Type) {
                    self.emit(Part::TypeName, next);
                } else if matches!(literal, Literal::Span) && words::unit(word) {
                    self.emit(Part::Unit, next);
                } else {
                    self.at = next;
                }
            } else {
                self.at += 1;
            }
        }
        self.at = end;
    }
}

fn raw_guid(rest: &[u8]) -> bool {
    rest.len() >= 36
        && rest[8] == b'-'
        && rest[13] == b'-'
        && rest[18] == b'-'
        && rest[23] == b'-'
        && rest[..8]
            .iter()
            .chain(&rest[9..13])
            .chain(&rest[14..18])
            .chain(&rest[19..23])
            .chain(&rest[24..36])
            .all(u8::is_ascii_hexdigit)
}
