use super::names::Position;
use super::{Declaration as D, MAX_DEPTH, Operator, Part, Scala, Scanner, Sink};
use crate::ascii;

pub(super) fn scan(_: Scala, source: &str, sink: &mut impl Sink<Part>) {
    let mut scanner = Scanner {
        source,
        bytes: source.as_bytes(),
        sink,
        cursor: 0,
    };
    if source.starts_with("#!") {
        let end = ascii::line_end(source.as_bytes());
        scanner.sink.token(Part::Shebang, 0..end);
        scanner.sink.token(Part::ShebangBody, 2..end);
        scanner.cursor = end;
    }
    scanner.sequence(Group::Root, 0);
}

// A group only needs its own previous significant role. Closing type
// parameters restores the declaration, e.g. `class Box[T](value: T)`.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Group {
    Root,
    Block,
    EnumBody,
    Staged,
    Parens,
    ClassParameters,
    Parameters,
    Types,
    Access,
    Splice,
}

impl<S: Sink<Part>> Scanner<'_, S> {
    pub(super) fn sequence(&mut self, group: Group, depth: u8) {
        use Position::*;
        let close = match group {
            Group::Root => None,
            Group::Splice | Group::Block | Group::EnumBody | Group::Staged => Some(b'}'),
            Group::Parens | Group::Parameters | Group::ClassParameters => Some(b')'),
            Group::Types | Group::Access => Some(b']'),
        };
        // A case can have typed arguments in both a declaration and a pattern.
        // Keep the header through extends/derives and the body across case lines.
        let mut statement = if group == Group::EnumBody {
            EnumStart
        } else {
            Start
        };
        let mut position = statement;
        while let Some(&byte) = self.bytes.get(self.cursor) {
            let at = self.cursor;
            if Some(byte) == close {
                return;
            }
            position = match byte {
                b' ' | b'\t' => {
                    self.cursor += ascii::skip_spaces(&self.bytes[at..]);
                    continue;
                }
                b'\n' | b'\r' | b';' => {
                    self.cursor += 1;
                    statement
                }
                b'/' if matches!(self.bytes.get(at + 1), Some(b'/' | b'*')) => {
                    self.comment();
                    continue;
                }
                b'"' => {
                    self.string(at, depth);
                    Value
                }
                b'\'' => {
                    self.single_quote();
                    Value
                }
                b'0'..=b'9' => {
                    self.number(at);
                    Value
                }
                b'.' if self.bytes.get(at + 1).is_some_and(u8::is_ascii_digit) => {
                    self.number(at);
                    Value
                }
                b'-' if !matches!(position, Value)
                    && self.bytes.get(at + 1).is_some_and(u8::is_ascii_digit) =>
                {
                    self.number(at + 1);
                    Value
                }
                b'.' => {
                    self.consume(Part::Delimiter, at + 1);
                    if matches!(position, Qualified) {
                        Type
                    } else {
                        Member
                    }
                }
                b',' => {
                    self.consume(Part::Delimiter, at + 1);
                    if matches!(position, EnumCases) {
                        EnumCases
                    } else {
                        Start
                    }
                }
                b':' if matches!(statement, Header(D::Enum)) => {
                    statement = EnumStart;
                    self.operator(position, group)
                }
                b'$' if self.bytes.get(at + 1) == Some(&b'{') => {
                    self.consume(Part::Staging, at + 1);
                    self.group(Group::Staged, depth);
                    Value
                }
                b'(' | b'[' | b'{' => {
                    let inner = match (byte, position) {
                        (b'[', Access) => Group::Access,
                        (b'[', _) => Group::Types,
                        (b'{', _) if matches!(statement, Header(D::Enum)) => {
                            statement = Start;
                            Group::EnumBody
                        }
                        (b'{', _) => Group::Block,
                        (_, Header(D::Class | D::Enum) | EnumCases) => Group::ClassParameters,
                        (_, Header(D::Function | D::Given)) => Group::Parameters,
                        _ => Group::Parens,
                    };
                    self.group(inner, depth);
                    match (byte, position) {
                        (b'[' | b'(', Header(_) | EnumCases) | (b'[', Type) => position,
                        _ => Value,
                    }
                }
                b')' | b']' | b'}' => {
                    // A mismatched closer is still useful in a partial document.
                    self.consume(
                        if byte == b'}' {
                            Part::BraceClose
                        } else {
                            Part::Bracket
                        },
                        at + 1,
                    );
                    Value
                }
                b'@' if !matches!(position, Value | Member) && self.starts_name(at + 1) => {
                    self.annotation(depth);
                    Start
                }
                _ if self.starts_name(at) => {
                    let next = self.word(group, position, depth);
                    statement = match (position, next) {
                        (_, Header(D::Enum)) => next,
                        (EnumStart, EnumCases) => EnumStart,
                        (EnumStart, _) | (_, Name(_)) => Start,
                        _ => statement,
                    };
                    next
                }
                _ => self.operator(position, group),
            };
        }
    }

    fn group(&mut self, group: Group, depth: u8) {
        let at = self.cursor;
        if self.bytes[at..].starts_with(b"()") {
            self.sink.token(Part::EmptyArguments, at..at + 2);
            self.consume(Part::BareBracket, at + 1);
            self.consume(Part::BareBracket, at + 2);
            return;
        }
        let (open, close) = match group {
            Group::Block | Group::EnumBody => (Part::BraceOpen, Part::BraceClose),
            Group::Staged => (Part::StagedBrace, Part::BraceClose),
            _ => (Part::Bracket, Part::Bracket),
        };
        self.consume(open, at + 1);
        if depth < MAX_DEPTH {
            self.sequence(group, depth + 1);
            if self.cursor < self.bytes.len() {
                self.consume(close, self.cursor + 1);
            }
        }
    }

    pub(super) fn operator_end(&self, mut end: usize) -> usize {
        while let Some(&byte) = self.bytes.get(end) {
            if byte == b'/' && matches!(self.bytes.get(end + 1), Some(b'/' | b'*')) {
                break;
            }
            if is_operator(byte) {
                end += 1;
            } else if byte >= 128
                && self.source[end..].starts_with(|ch| {
                    matches!(ch,
                        '\u{2190}'..='\u{22ff}' | '\u{27c0}'..='\u{27ff}' | '\u{2900}'..='\u{2aff}'
                    )
                })
            {
                // Arrows and mathematical operators can form symbolic names.
                end = ascii::next_char(self.source, end);
            } else {
                break;
            }
        }
        end
    }

    fn operator(&mut self, position: Position, group: Group) -> Position {
        use Position::*;
        let at = self.cursor;
        let end = self.operator_end(at);
        if end == at {
            self.cursor = ascii::next_char(self.source, at);
            return Start;
        }
        let op = &self.source[at..end];
        if matches!(position, Name(D::Function)) {
            self.consume(Part::SymbolicMethod, end);
            return Header(D::Function);
        }
        if op == ":" && matches!(position, ParameterColon) {
            self.consume(Part::ParameterColon, end);
            return Type;
        }
        let kind = match op {
            "!" | "||" | "&&" => Operator::Logical,
            "*" | "-" | "+" | "/" | "%" | "~" => Operator::Arithmetic,
            "=" | ">" | "<" | "==" | "!=" | "<=" | ">=" => Operator::Comparison,
            _ => Operator::General,
        };
        self.consume(Part::Operator(kind), end);
        match op {
            ":" | "<:" | ">:" => Type,
            "=" if matches!(position, Header(D::Alias)) => Type,
            "=" => Start,
            "=>" | "<-" | "@" | "⇒" | "←" => {
                self.sink.token(Part::Infix, at..end);
                Start
            }
            _ => {
                if matches!(position, Value) && !(op == "*" && self.bytes.get(end) == Some(&b')')) {
                    self.sink.token(Part::Infix, at..end);
                    self.sink.token(Part::SymbolicOperator, at..end);
                } else if matches!(position, Member) {
                    self.sink.token(Part::SymbolicOperator, at..end);
                }
                if group == Group::Types { Type } else { Start }
            }
        }
    }
}

fn is_operator(byte: u8) -> bool {
    matches!(
        byte,
        b'!' | b'#'
            | b'%'
            | b'&'
            | b'*'
            | b'+'
            | b'-'
            | b'/'
            | b':'
            | b'<'
            | b'='
            | b'>'
            | b'?'
            | b'@'
            | b'^'
            | b'|'
            | b'~'
            | b'\\'
    )
}

impl<S: Sink<Part>> Scanner<'_, S> {
    fn annotation(&mut self, depth: u8) {
        let at = self.cursor;
        self.sink.open(Part::Attribute, at);
        self.consume(Part::Operator(Operator::General), at + 1);
        self.sink.token(Part::Infix, at..at + 1);
        while self.starts_name(self.cursor) {
            let end = self.name_end(self.cursor);
            if self.bytes.get(end) != Some(&b'.') {
                let upper = self.bytes[self.cursor].is_ascii_uppercase();
                self.consume(if upper { Part::Type } else { Part::TypeName }, end);
                break;
            }
            self.consume(Part::Namespace, end);
            self.consume(Part::Delimiter, end + 1);
        }
        if self.bytes.get(self.cursor) == Some(&b'(') {
            self.group(Group::Parens, depth);
        }
        self.sink.close(self.cursor);
    }
}
