//! Name positions are local to each delimited group. Consume a complete
//! value at a time, emitting enclosing scopes as soon as they are known.

use super::{Part, SurrealQl, literals, words};
use crate::{ascii, code, projection::Sink};

const MAX_DEPTH: usize = 32;

#[derive(Clone, Copy, PartialEq)]
enum Group {
    File,
    Arguments,
    Parentheses,
    Array,
    Block,
    RecordObject,
}

impl Group {
    fn next(self) -> Next {
        match self {
            Self::Block | Self::RecordObject => Next::Key,
            _ => Next::Value,
        }
    }

    fn close(self) -> Option<u8> {
        match self {
            Self::File => None,
            Self::Arguments | Self::Parentheses => Some(b')'),
            Self::Array => Some(b']'),
            Self::Block | Self::RecordObject => Some(b'}'),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Next {
    Value,
    Complete,
    Key,
    Assignment,
    Member,
    Name,
    Define,
}

#[derive(Clone, Copy, PartialEq)]
enum Clause {
    Other,
    Set,
    Relate,
    Function,
    Table,
}

#[derive(Clone, Copy, PartialEq)]
enum TypeContext {
    Annotation,
    Cast,
    Table,
}

struct Context {
    next: Next,
    clause: Clause,
}

struct Scanner<'s, 'o, S> {
    source: &'s str,
    bytes: &'s [u8],
    at: usize,
    depth: usize,
    sink: &'o mut S,
}

pub(super) fn scan<'s>(_: SurrealQl, source: &'s str, sink: &mut impl Sink<Part<'s>>) {
    let mut scanner = Scanner {
        source,
        bytes: source.as_bytes(),
        at: 0,
        depth: 0,
        sink,
    };
    scanner.body(Group::File);
}

impl<'s, S: Sink<Part<'s>>> Scanner<'s, '_, S> {
    fn rest(&self) -> &'s [u8] {
        &self.bytes[self.at..]
    }

    fn emit(&mut self, part: Part<'s>, end: usize) {
        self.sink.token(part, self.at..end);
        self.at = end;
    }

    fn take(&mut self, part: Part<'s>, len: usize) {
        self.emit(part, self.at + len);
    }

    fn spaces(&self, at: usize) -> usize {
        at + ascii::skip_spaces(&self.bytes[at..])
    }

    fn name_end(&self, at: usize) -> usize {
        code::ident_end(self.source, at, &[])
    }

    fn starts_name(&self, at: usize) -> bool {
        self.bytes.get(at).is_some_and(|ch| {
            ch.is_ascii_alphabetic()
                || *ch == b'_'
                || (!ch.is_ascii() && self.source[at..].starts_with(unicode_ident::is_xid_start))
        })
    }

    fn colon(&self, at: usize) -> bool {
        self.bytes.get(at) == Some(&b':') && self.bytes.get(at + 1) != Some(&b':')
    }

    fn comment(&mut self) -> bool {
        let role = match self.rest() {
            [b'-', b'-', ..] => Part::DashComment,
            [b'/', b'/', ..] => Part::SlashComment,
            [b'#', ..] => Part::HashComment,
            [b'/', b'*', ..] => {
                self.emit(
                    Part::BlockComment,
                    code::block_comment_end(self.bytes, self.at, false),
                );
                return true;
            }
            _ => return false,
        };
        self.take(role, ascii::line_end(self.rest()));
        true
    }

    fn group(&mut self, group: Group) {
        let wrapper = match group {
            Group::Arguments => Some(Part::Arguments),
            Group::Block => Some(Part::Object),
            _ => None,
        };
        if let Some(role) = wrapper {
            self.sink.open(role, self.at);
        }
        self.take(Part::Bracket, 1);
        if self.depth < MAX_DEPTH {
            self.depth += 1;
            self.body(group);
            self.depth -= 1;
        }
        if wrapper.is_some() {
            self.sink.close(self.at);
        }
    }

    fn body(&mut self, group: Group) {
        let mut ctx = Context {
            next: group.next(),
            clause: Clause::Other,
        };
        while let Some(&ch) = self.rest().first() {
            if ch.is_ascii_whitespace() {
                self.at += 1;
                continue;
            }
            if group.close() == Some(ch) {
                self.take(Part::Bracket, 1);
                return;
            }
            if matches!(ch, b'-' | b'/' | b'#') && self.comment() {
                continue;
            }
            let start = self.at;
            ctx.next = self.value(ch, group, &mut ctx);
            debug_assert!(self.at > start);
        }
    }

    fn value(&mut self, ch: u8, group: Group, ctx: &mut Context) -> Next {
        match ch {
            b'(' => self.group(Group::Parentheses),
            b'[' => self.group(Group::Array),
            b'{' => self.group(Group::Block),
            b')' | b']' | b'}' => self.take(Part::Bracket, 1),
            b',' => {
                self.take(
                    if group == Group::Array {
                        Part::ArrayComma
                    } else {
                        Part::Delimiter
                    },
                    1,
                );
                return if ctx.clause == Clause::Set {
                    Next::Assignment
                } else {
                    group.next()
                };
            }
            b':' => {
                self.take(Part::Delimiter, 1);
                return Next::Value;
            }
            b';' => {
                self.at += 1;
                ctx.clause = Clause::Other;
                return Next::Value;
            }
            b'.' if !matches!(self.bytes.get(self.at + 1), Some(b'.' | b'?')) => {
                self.at += 1;
                return Next::Member;
            }
            b'$' => self.parameter(),
            b'@' => {
                self.search();
                return Next::Value;
            }
            b'\'' | b'"' => self.quoted(self.at, Part::String(ch)),
            b'0'..=b'9' => self.number(),
            b'/' if ctx.next != Next::Complete => {
                self.emit(Part::Regex, literals::regex_end(self.bytes, self.at));
            }
            b'<' if ctx.next != Next::Complete && self.starts_name(self.at + 1) => {
                self.sink.open(Part::Annotation, self.at);
                self.types(TypeContext::Cast);
                self.sink.close(self.at);
                return Next::Value;
            }
            _ if self.starts_name(self.at) => return self.word(ctx),
            _ if self.quoted_name(self.at) => {
                let (_, end) = literals::quoted(self.source, self.at, |_| {});
                if ctx.next != Next::Key && self.colon(end) {
                    self.record(end);
                } else {
                    self.quoted(self.at, Part::QuotedName);
                }
            }
            _ => return self.symbol(ctx.clause),
        }
        Next::Complete
    }

    fn number(&mut self) {
        let (part, end) = literals::number(self.bytes, self.at);
        self.emit(part, end);
    }

    fn quoted_name(&self, at: usize) -> bool {
        self.source[at..].starts_with(['`', '⟨'])
    }

    fn quoted(&mut self, open: usize, part: Part<'s>) {
        self.sink.open(part, self.at);
        let (_, end) = literals::quoted(self.source, open, |range| {
            self.sink.token(Part::Escape, range)
        });
        self.at = end;
        self.sink.close(end);
    }

    fn parameter(&mut self) {
        let start = self.at + 1;
        let end = if self.quoted_name(start) {
            literals::quoted(self.source, start, |_| {}).1
        } else {
            self.name_end(start)
        };
        let colon = self.spaces(end);
        if end > start && self.colon(colon) {
            self.sink.open(Part::Annotation, self.at);
            self.emit(Part::Parameter, end);
            self.at = colon;
            self.take(Part::TypeSeparator, 1);
            self.types(TypeContext::Annotation);
            self.sink.close(self.at);
        } else {
            self.emit(Part::Parameter, end);
        }
    }

    fn word(&mut self, ctx: &mut Context) -> Next {
        let start = self.at;
        let end = self.name_end(start);
        let raw = &self.source[start..end];
        if let Some(&quote @ (b'\'' | b'"')) = self.bytes.get(end)
            && matches!(
                raw,
                "r" | "u" | "s" | "d" | "b" | "f" | "ts" | "ivl" | "pd" | "pt"
            )
        {
            self.quoted(end, Part::String(quote));
            return Next::Complete;
        }
        let next = self.spaces(end);
        if ctx.next == Next::Key && self.colon(next) {
            self.emit(Part::Key, end);
            return Next::Complete;
        }
        // A table may be called 'user' or 'order'. Check its row before
        // looking up clause words, without consuming a namespace separator.
        if self.colon(end) {
            self.record(end);
            return Next::Complete;
        }
        let mut scratch = [0; 24];
        let key = ascii::lowercase(raw, &mut scratch).unwrap_or("");
        let part = words::classify(key);
        if self.bytes[end..].starts_with(b"::")
            || (self.bytes.get(next) == Some(&b'(')
                && (ctx.next == Next::Member
                    || !matches!(part, Part::Keyword | Part::WordOperator | Part::Is)))
        {
            self.function(end);
            if ctx.clause == Clause::Function {
                self.return_type();
                ctx.clause = Clause::Other;
            }
            return Next::Complete;
        }
        match ctx.next {
            Next::Member => self.emit(Part::Member, end),
            Next::Assignment => {
                self.emit(Part::Identifier, end);
                self.sink.token(Part::Assignment, start..end);
            }
            Next::Name if !matches!(key, "only" | "table" | "if" | "overwrite") => {
                self.emit(Part::Identifier, end);
            }
            _ if key == "type" => {
                self.sink.open(Part::Annotation, start);
                self.emit(Part::TypeKeyword, end);
                if ctx.next == Next::Define {
                    self.type_definition();
                }
                self.types(if ctx.clause == Clause::Table {
                    TypeContext::Table
                } else {
                    TypeContext::Annotation
                });
                self.sink.close(self.at);
            }
            _ if matches!(part, Part::Keyword) => {
                self.emit(part, end);
                return Self::keyword(key, ctx);
            }
            _ if matches!(part, Part::WordOperator | Part::Is) => {
                let tail = self.name_end(next);
                if matches!(part, Part::Is) && self.source[next..tail].eq_ignore_ascii_case("not") {
                    self.emit(Part::IsNot, tail);
                    self.sink.token(Part::KeywordComponent, start..end);
                    self.sink.token(Part::KeywordComponent, next..tail);
                } else {
                    self.emit(part, end);
                    self.sink.token(Part::KeywordComponent, start..end);
                }
                return Next::Value;
            }
            _ => self.emit(part, end),
        }
        Next::Complete
    }

    fn keyword(key: &str, ctx: &mut Context) -> Next {
        match key {
            "set" | "unset" => {
                ctx.clause = Clause::Set;
                Next::Assignment
            }
            "define" | "alter" => Next::Define,
            "function" if ctx.next == Next::Define => {
                ctx.clause = Clause::Function;
                Next::Value
            }
            "table" if ctx.next == Next::Define => {
                ctx.clause = Clause::Table;
                Next::Name
            }
            "if" | "not" if matches!(ctx.clause, Clause::Function | Clause::Table) => Next::Value,
            "drop" if ctx.clause == Clause::Table => Next::Value,
            "relate" => {
                ctx.clause = Clause::Relate;
                Next::Name
            }
            "from" | "into" | "table" | "field" | "create" | "delete" | "update" | "upsert"
            | "only" | "on" | "ns" | "db" | "as" | "overwrite" | "exists" => Next::Name,
            _ => {
                ctx.clause = Clause::Other;
                Next::Value
            }
        }
    }

    fn function(&mut self, mut end: usize) {
        loop {
            while self.bytes[end..].starts_with(b"::") && self.starts_name(end + 2) {
                end = self.name_end(end + 2);
            }
            self.emit(Part::Function, end);
            let Some(version) = literals::version_end(self.bytes, end) else {
                break;
            };
            self.emit(Part::Version, version);
            if !self.rest().starts_with(b"::") || !self.starts_name(version + 2) {
                break;
            }
            end = self.name_end(version + 2);
        }
        let paren = self.spaces(self.at);
        if self.bytes.get(paren) == Some(&b'(') {
            self.at = paren;
            self.group(Group::Arguments);
        }
    }

    fn record(&mut self, end: usize) {
        self.sink.open(Part::Record, self.at);
        self.emit(Part::RecordName, end);
        self.take(Part::Delimiter, 1);
        self.record_key();
        if self.rest().starts_with(b">..") {
            self.take(Part::Operator(">"), 1);
        }
        if self.rest().starts_with(b"..") && !self.rest().starts_with(b"...") {
            self.take(Part::Operator(".."), 2);
            if self.rest().starts_with(b"=") {
                self.take(Part::Operator("="), 1);
            }
            if self.rest().first().is_some_and(u8::is_ascii_digit) {
                self.number();
            } else {
                self.record_key();
            }
        }
        self.sink.close(self.at);
    }

    fn record_key(&mut self) {
        match self.rest() {
            [b'[', ..] => self.group(Group::Array),
            [b'{', ..] => self.group(Group::RecordObject),
            [b'u', quote @ (b'"' | b'\''), ..] => self.quoted(self.at + 1, Part::String(*quote)),
            [b'0'..=b'9', ..] | [b'-', b'0'..=b'9', ..] => {
                let start = self.at + usize::from(self.rest()[0] == b'-');
                let digits = code::digits(self.bytes, start, 10);
                let end = self.name_end(digits);
                let part = if end == digits {
                    Part::RecordNumber
                } else {
                    Part::RecordName
                };
                self.emit(part, end);
            }
            _ if self.quoted_name(self.at) => {
                let (content, end) = literals::quoted(self.source, self.at, |_| {});
                self.sink.token(Part::RecordName, content);
                self.at = end;
            }
            _ => {
                let end = self.name_end(self.at);
                if end > self.at && self.bytes.get(end) == Some(&b'(') {
                    self.function(end);
                } else {
                    self.emit(Part::RecordName, end);
                }
            }
        }
    }

    // An arrow after a function signature introduces its return type.
    // An arrow after a call, as in fn::owner()->owns, traverses a graph.
    fn return_type(&mut self) {
        let arrow = self.spaces(self.at);
        if self.bytes[arrow..].starts_with(b"->") {
            self.sink.open(Part::Annotation, self.at);
            self.at = arrow;
            self.take(Part::Operator("->"), 2);
            self.types(TypeContext::Annotation);
            self.sink.close(self.at);
        }
    }

    fn type_definition(&mut self) {
        // DEFINE TYPE [IF NOT EXISTS | OVERWRITE] name AS body
        loop {
            self.at = self.spaces(self.at);
            let end = self.name_end(self.at);
            let raw = &self.source[self.at..end];
            if !matches!(
                ascii::lowercase(raw, &mut [0; 9]),
                Some("if" | "not" | "exists" | "overwrite")
            ) {
                self.emit(Part::TypeName, end);
                break;
            }
            self.emit(Part::TypeKeyword, end);
        }
        self.at = self.spaces(self.at);
        let end = self.name_end(self.at);
        if self.source[self.at..end].eq_ignore_ascii_case("as") {
            self.emit(Part::TypeKeyword, end);
        }
    }

    /// Generic commas inside types must not finish an argument's annotation.
    /// Each parameterized type wraps its components in a wider Zed capture.
    fn types(&mut self, context: TypeContext) {
        let cast = context == TypeContext::Cast;
        let mut depth = 0;
        let mut expect = true;
        loop {
            self.at = self.spaces(self.at);
            let Some(&ch) = self.rest().first() else {
                break;
            };
            if self.comment() {
                continue;
            }
            if ch == b'<' && cast && depth == 0 {
                self.take(Part::TypeBracket, 1);
                depth += 1;
            } else if matches!(ch, b'>' | b']') && depth > 0 {
                self.take(Part::TypeBracket, 1);
                depth -= 1;
                if cast && depth == 0 {
                    return;
                }
                self.sink.close(self.at);
                expect = false;
            } else if ch == b'|' || (matches!(ch, b',' | b':') && depth > 0) {
                self.take(
                    if ch == b'|' {
                        Part::Union
                    } else {
                        Part::TypeSeparator
                    },
                    1,
                );
                expect = true;
            } else if !expect {
                break;
            } else if ch == b'[' && depth < MAX_DEPTH {
                self.sink.open(Part::Type, self.at);
                self.take(Part::TypeBracket, 1);
                depth += 1;
            } else if self.starts_name(self.at) {
                let end = self.name_end(self.at);
                let next = self.spaces(end);
                let generic = depth < MAX_DEPTH && self.bytes.get(next) == Some(&b'<');
                if generic {
                    self.sink.open(Part::Type, self.at);
                }
                let part = match ascii::lowercase(&self.source[self.at..end], &mut [0; 8]) {
                    Some("any" | "normal" | "relation")
                        if context == TypeContext::Table && depth == 0 =>
                    {
                        Part::TableKind
                    }
                    Some("none" | "null") => Part::Void,
                    Some("f16" | "f32" | "f64" | "i8" | "i16" | "i32" | "i64" | "u8") => {
                        Part::IndexType
                    }
                    _ => Part::TypeName,
                };
                self.emit(part, end);
                if generic {
                    self.at = next;
                    self.take(Part::TypeBracket, 1);
                    depth += 1;
                }
                expect = generic;
            } else if ch.is_ascii_digit() {
                self.number();
                expect = false;
            } else if matches!(ch, b'\'' | b'"') {
                self.quoted(self.at, Part::String(ch));
                expect = false;
            } else {
                break;
            }
        }
        // The initial '<' of a cast belongs to the outer annotation.
        for _ in usize::from(cast)..depth {
            self.sink.close(self.at);
        }
    }

    fn symbol(&mut self, clause: Clause) -> Next {
        let start = self.at;
        let width = match self.rest() {
            [b'<', b'-', b'>', ..] | [b'+', b'?', b'=', ..] | [b'.', b'.', b'.', ..] => 3,
            [b'<' | b'!' | b'*' | b'?', b'~', ..]
            | [
                b'!' | b'=' | b'?' | b'*' | b'<' | b'>' | b'+' | b'-',
                b'=',
                ..,
            ]
            | [b'?', b'?' | b':', ..]
            | [b'.', b'.' | b'?', ..]
            | [b'&', b'&', ..]
            | [b'|', b'|', ..]
            | [b'*', b'*', ..]
            | [b'-', b'>', ..]
            | [b'<', b'-', ..] => 2,
            [b'<', b'|', ..] => self.knn_width().unwrap_or(1),
            [
                b'=' | b'+' | b'-' | b'*' | b'/' | b'%' | b'!' | b'~' | b'<' | b'>',
                ..,
            ] => 1,
            _ => {
                let end = ascii::next_char(self.source, start);
                if matches!(
                    &self.source[start..end],
                    "…" | "×"
                        | "∙"
                        | "÷"
                        | "∋"
                        | "∌"
                        | "⊇"
                        | "⊃"
                        | "⊅"
                        | "∈"
                        | "∉"
                        | "⊆"
                        | "⊂"
                        | "⊄"
                ) {
                    self.emit(Part::Operator(&self.source[start..end]), end);
                } else {
                    self.at = end;
                }
                return Next::Value;
            }
        };
        let op = &self.source[start..start + width];
        if matches!(op, "->" | "<-" | "<->" | "<~") {
            if clause != Clause::Relate {
                self.path(width);
                return Next::Complete;
            }
            self.take(Part::Operator(op), width);
            return Next::Name;
        }
        self.take(Part::Operator(op), width);
        if matches!(op, ".?" | "...") {
            Next::Member
        } else {
            Next::Value
        }
    }

    // A full-text operator can select an index and a match mode.
    fn search(&mut self) {
        let start = self.at;
        self.at += 1;
        let index = self.at;
        let end = code::digits(self.bytes, index, 10);
        let comma = self.bytes.get(end) == Some(&b',');
        let mode = end + usize::from(comma);
        let stop = self.name_end(mode);
        if self.bytes.get(stop) != Some(&b'@') || (comma != (end > index && stop > mode)) {
            return;
        }
        if stop > mode
            && !matches!(
                ascii::lowercase(&self.source[mode..stop], &mut [0; 3]),
                Some("and" | "or")
            )
        {
            return;
        }
        self.at = stop + 1;
        self.sink
            .token(Part::Operator(&self.source[start..self.at]), start..self.at);
        if end > index {
            self.sink.token(Part::Integer, index..end);
        }
        if stop > mode {
            self.sink.token(Part::WordOperator, mode..stop);
        }
    }

    fn knn_width(&self) -> Option<usize> {
        let mut i = 2;
        while self
            .rest()
            .get(i)
            .is_some_and(|ch| ch.is_ascii_alphanumeric() || *ch == b',')
        {
            i += 1;
        }
        self.rest()[i..].starts_with(b"|>").then_some(i + 2)
    }

    /// The Zed graph_path includes both the arrow and target. VS Code
    /// classifies the arrow independently from its identifier or predicate.
    fn path(&mut self, width: usize) {
        self.sink.open(Part::Path, self.at);
        self.take(Part::Arrow, width);
        self.at = self.spaces(self.at);
        match self.rest().first() {
            Some(b'(') => self.group(Group::Parentheses),
            Some(b'?') => self.at += 1,
            _ if self.starts_name(self.at) => {
                let end = self.name_end(self.at);
                if self.colon(end) {
                    self.record(end);
                } else {
                    self.emit(Part::Identifier, end);
                }
            }
            _ if self.quoted_name(self.at) => self.quoted(self.at, Part::QuotedName),
            _ => {}
        }
        self.sink.close(self.at);
    }
}
