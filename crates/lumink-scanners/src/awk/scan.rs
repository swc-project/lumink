//! Only a preceding value makes a slash divide. The caller owns the closing
//! delimiter, so a control header can start a statement where a call ends a value.

mod literals;

use super::{Awk, Name, Part};
use crate::{ascii, projection::Sink};

pub(super) fn scan(_: Awk, source: &str, sink: &mut impl Sink<Part>) {
    Scanner {
        source,
        at: usize::from(source.starts_with('\u{feff}')) * '\u{feff}'.len_utf8(),
        sink,
    }
    .program();
}

struct Scanner<'src, 'out, S> {
    source: &'src str,
    at: usize,
    sink: &'out mut S,
}

// Only groups and indirect field selectors recurse. Blocks use a counter.
const MAX_DEPTH: u8 = 32;

#[derive(Clone, Copy, PartialEq)]
enum Position {
    Operand,
    Value,
    Continued,
}

#[derive(Clone, Copy, PartialEq)]
enum Context {
    Statement,
    Group,
    For,
}

fn ident(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

impl<'src, S: Sink<Part>> Scanner<'src, '_, S> {
    #[inline]
    fn rest(&self) -> &'src [u8] {
        &self.source.as_bytes()[self.at..]
    }

    #[inline]
    fn take(&mut self, part: Part, len: usize) {
        self.sink.token(part, self.at..self.at + len);
        self.at += len;
    }

    fn spaces(&mut self) {
        loop {
            self.at += ascii::skip_spaces(self.rest());
            self.at += match self.rest() {
                [b'\\', b'\r', b'\n', ..] => 3,
                [b'\\', b'\n', ..] => 2,
                [b'\x0b' | b'\x0c', ..] => 1,
                _ => break,
            };
        }
    }

    fn program(&mut self) {
        let mut blocks = 0usize;
        loop {
            self.spaces();
            let bytes = self.rest();
            match bytes {
                [] => break,
                [b'\r' | b'\n' | b';', ..] => self.at += 1,
                [b'#', ..] => self.take(Part::Comment, ascii::line_end(bytes)),
                [b'{', ..] => {
                    blocks += 1;
                    self.at += 1;
                }
                [b'}', ..] => {
                    blocks = blocks.saturating_sub(1);
                    self.at += 1;
                }
                _ if blocks != 0 => {
                    self.sequence(Context::Statement, 0);
                }
                [b'f' | b'B' | b'E' | b'@', ..] if self.header() => {}
                _ => {
                    self.sink.open(Part::Pattern, self.at);
                    let end = self.sequence(Context::Statement, 0);
                    self.sink.close(end);
                }
            }
        }
    }

    fn header(&mut self) -> bool {
        let bytes = self.rest();
        let prefix = usize::from(bytes[0] == b'@');
        let len = prefix + ascii::word_len(&bytes[prefix..]);
        match &bytes[..len] {
            b"BEGIN" | b"END" | b"BEGINFILE" | b"ENDFILE" => self.take(Part::SpecialPattern, len),
            b"@include" | b"@load" | b"@namespace" => {
                self.take(Part::Directive, len);
                self.spaces();
                if self.rest().starts_with(b"\"") {
                    self.string();
                }
            }
            b"func" | b"function" => {
                self.take(Part::FunctionKeyword, len);
                self.spaces();
                if self.rest().first().is_some_and(|b| ident(*b)) {
                    self.name(ascii::word_len(self.rest()), true);
                    self.spaces();
                    if self.rest().starts_with(b"(") {
                        self.parameters();
                    }
                }
            }
            _ => return false,
        }
        true
    }

    fn parameters(&mut self) {
        self.take(Part::ParametersBegin, 1);
        loop {
            self.spaces();
            let bytes = self.rest();
            match bytes {
                [b')', ..] => {
                    self.take(Part::ParametersEnd, 1);
                    break;
                }
                [b',', ..] => self.take(Part::Comma, 1),
                [b'#', ..] => self.take(Part::Comment, ascii::line_end(bytes)),
                [b'\r' | b'\n', ..] => self.at += 1,
                [b, ..] if ident(*b) => self.take(Part::Parameter, ascii::word_len(bytes)),
                _ => break,
            }
        }
    }

    // The end of the last token excludes trailing spaces from a pattern.
    fn sequence(&mut self, mut context: Context, depth: u8) -> usize {
        use Position::*;
        let mut position = Operand;
        let mut end = self.at;
        loop {
            self.spaces();
            let bytes = self.rest();
            position = match bytes {
                [] | [b'{' | b'}', ..] => break,
                [b')' | b']', ..] if context != Context::Statement => break,
                [b';', ..] if context == Context::Statement => break,
                [b'\r' | b'\n' | b'#', ..] if position == Continued => {
                    if bytes[0] == b'#' {
                        self.take(Part::Comment, ascii::line_end(bytes));
                        end = self.at;
                    } else {
                        self.at += 1;
                    }
                    continue;
                }
                [b'\r' | b'\n' | b'#', ..] => break,
                [b';', ..] => {
                    context = Context::Group;
                    self.at += 1;
                    Operand
                }
                [b',', ..] => {
                    self.take(Part::Comma, 1);
                    Continued
                }
                [b, ..] if ident(*b) => self.word(context, depth),
                [b')' | b']', ..] => {
                    self.take(
                        if bytes[0] == b')' {
                            Part::Paren
                        } else {
                            Part::Index
                        },
                        1,
                    );
                    Value
                }
                _ if self.primary(position, depth) => Value,
                _ => self.operator(position),
            };
            end = self.at;
        }
        end
    }

    fn primary(&mut self, position: Position, depth: u8) -> bool {
        match self.rest() {
            [b'(' | b'[', ..] => self.group(Context::Group, depth),
            [b'$', ..] => self.field(depth),
            [b'"', ..] => self.string(),
            [b'/', ..] if position != Position::Value => self.regexp(),
            [b'@', b'/', ..] => {
                self.at += 1;
                self.regexp();
            }
            [b'0'..=b'9', ..] | [b'.', b'0'..=b'9', ..] => self.number(),
            _ => return false,
        }
        true
    }

    fn operator(&mut self, position: Position) -> Position {
        let (part, len) = match self.rest() {
            [b'+', b'+', ..] | [b'-', b'-', ..] => {
                self.take(Part::Assignment, 2);
                return if position == Position::Value {
                    Position::Value
                } else {
                    Position::Operand
                };
            }
            [b'&', b'&', ..] | [b'|', b'|', ..] => (Part::Boolean, 2),
            [b'!', b'~', ..] | [b'<' | b'>' | b'!' | b'=', b'=', ..] => (Part::Comparison, 2),
            [b'*', b'*', b'=', ..] => (Part::Assignment, 3),
            [b'>', b'>', ..] | [b'+' | b'-' | b'*' | b'/' | b'%' | b'^', b'=', ..] => {
                (Part::Assignment, 2)
            }
            [b'=', ..] => (Part::Assignment, 1),
            [b'<' | b'>' | b'~', ..] => (Part::Comparison, 1),
            [b'*', b'*', ..] => (Part::Arithmetic, 2),
            [b'+' | b'-' | b'*' | b'/' | b'%' | b'^', ..] => (Part::Arithmetic, 1),
            [b'!', ..] => (Part::Boolean, 1),
            [b'?' | b':', ..] => (Part::Ternary, 1),
            [b'|', ..] => {
                let len = if self.rest().starts_with(b"|&") { 2 } else { 1 };
                let start = self.at;
                self.at += len;
                self.spaces();
                // Only output statements give a pipe its own Zed capture.
                if &self.rest()[..ascii::word_len(self.rest())] != b"getline" {
                    self.sink.token(Part::Pipe, start..start + len);
                }
                return Position::Operand;
            }
            _ => {
                self.at = ascii::next_char(self.source, self.at);
                return Position::Operand;
            }
        };
        self.take(part, len);
        if matches!((part, len), (Part::Boolean, 2) | (Part::Ternary, _)) {
            Position::Continued
        } else {
            Position::Operand
        }
    }

    fn group(&mut self, context: Context, depth: u8) {
        let (part, close) = if self.rest()[0] == b'(' {
            (Part::Paren, b')')
        } else {
            (Part::Index, b']')
        };
        self.take(part, 1);
        if depth < MAX_DEPTH {
            self.sequence(context, depth + 1);
            if self.rest().first() == Some(&close) {
                self.take(part, 1);
            }
        }
    }

    fn word(&mut self, context: Context, depth: u8) -> Position {
        let bytes = self.rest();
        let len = ascii::word_len(bytes);
        let word = &bytes[..len];
        match word {
            b"if" | b"while" | b"for" | b"switch" => {
                self.take(Part::Control, len);
                self.spaces();
                if self.rest().starts_with(b"(") {
                    let header = if word == b"for" {
                        Context::For
                    } else {
                        Context::Group
                    };
                    self.group(header, depth);
                }
            }
            b"else" | b"do" | b"break" | b"continue" | b"exit" | b"return" => {
                self.take(Part::Control, len)
            }
            b"case" | b"default" => {
                self.take(Part::Control, len);
                self.spaces();
                if word == b"case" {
                    self.operand(depth);
                    self.spaces();
                }
                // Consume the label separator before ternary scanning resumes.
                self.at += usize::from(self.rest().starts_with(b":"));
            }
            b"print" | b"printf" | b"next" => self.take(Part::Command, len),
            b"nextfile" => self.take(Part::NextFile, len),
            b"delete" => self.take(Part::Delete, len),
            b"in" => {
                let start = self.at;
                self.take(Part::In, len);
                if context != Context::For {
                    self.sink.token(Part::Membership, start..self.at);
                }
            }
            b"getline" => {
                self.getline(depth);
                return Position::Value;
            }
            _ => {
                self.name(len, false);
                return Position::Value;
            }
        }
        Position::Operand
    }

    fn name(&mut self, mut len: usize, definition: bool) {
        let qualified = matches!(&self.rest()[len..], [b':', b':', b, ..] if ident(*b));
        if qualified {
            self.take(Part::Namespace, len);
            self.take(Part::NamespaceSeparator, 2);
            len = ascii::word_len(self.rest());
        }
        let start = self.at;
        let part = if definition {
            Part::Definition
        } else if qualified {
            Part::Name(Name::User)
        } else {
            Part::Name(Name::classify(&self.source[start..start + len]))
        };
        self.take(part, len);
        if !qualified && (definition || self.rest().starts_with(b"(")) {
            self.sink.token(Part::Function, start..self.at);
        }
    }

    // In $1 the number capture precedes the operand's variable capture.
    // Computed selectors may contain children and need both parents first.
    fn field(&mut self, depth: u8) {
        let start = self.at;
        self.at += 1;
        self.spaces();
        let value = self.at;
        if self.rest().first().is_some_and(u8::is_ascii_digit) {
            let end = value + literals::number_len(self.rest());
            let (field, number) = if value == start + 1 {
                (Part::FieldNumber, Part::FieldIndex)
            } else {
                (Part::Field, Part::Number)
            };
            self.sink.token(field, start..end);
            self.sink.token(number, value..end);
            self.sink.token(Part::Field, value..end);
            self.at = end;
        } else if depth < MAX_DEPTH {
            self.sink.open(Part::Field, start);
            self.sink.open(Part::Field, value);
            self.operand(depth + 1);
            self.sink.close(self.at);
            self.sink.close(self.at);
        }
    }

    fn getline(&mut self, depth: u8) {
        self.sink.open(Part::Getline, self.at);
        self.take(Part::GetlineWord, 7);
        let mut end = self.at;
        self.spaces();
        if self.rest().first().is_some_and(|b| ident(*b) || *b == b'$') {
            self.operand(depth);
            end = self.at;
            self.spaces();
        }
        if self.rest().starts_with(b"<") && !self.rest().starts_with(b"<=") {
            self.take(Part::Input, 1);
            self.spaces();
            self.operand(depth);
            end = self.at;
        }
        self.sink.close(end);
    }

    // A selector includes array indices, calls and prefix updates. Leave
    // postfix updates outside, since $i++ increments the field itself.
    fn operand(&mut self, depth: u8) {
        while matches!(self.rest(), [b'+' | b'-' | b'!', ..]) {
            self.operator(Position::Operand);
            self.spaces();
        }
        if !self.rest().first().is_some_and(|b| ident(*b)) {
            self.primary(Position::Operand, depth);
            return;
        }
        self.name(ascii::word_len(self.rest()), false);
        if self.rest().starts_with(b"(") {
            self.group(Context::Group, depth);
        }
        while self.rest().starts_with(b"[") {
            self.group(Context::Group, depth);
        }
    }
}
