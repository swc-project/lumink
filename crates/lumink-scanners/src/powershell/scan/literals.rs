//! Expandable literals resume at the closing parenthesis of a subexpression.
//! Nested commands run through the same scanner with a fresh command position.

use memchr::{memchr, memchr3};

use super::{Group, Part, Scanner, Sink, Variable, ascii, words};

impl<S: Sink<Part>> Scanner<'_, '_, S> {
    pub(super) fn here_opens(&self) -> bool {
        let end = self.spaces(self.pos + 2);
        end == self.source.len() || matches!(self.byte(end), b'\r' | b'\n')
    }

    pub(super) fn string(&mut self, here: bool, depth: u8) {
        let delimiter = self.byte(self.pos + usize::from(here));
        let expandable = delimiter == b'"';
        let role = match (here, expandable) {
            (false, true) => Part::Double,
            (false, false) => Part::Single,
            (true, true) => Part::HereDouble,
            (true, false) => Part::HereSingle,
        };
        self.sink.open(role, self.pos);
        self.emit(Part::QuoteBegin, self.pos + 1 + usize::from(here));
        loop {
            let bytes = &self.bytes()[self.pos..];
            let next = if expandable {
                memchr3(delimiter, b'$', b'`', bytes)
            } else {
                memchr(delimiter, bytes)
            };
            let Some(offset) = next else {
                self.pos = self.source.len();
                break;
            };
            self.pos += offset;
            let following = self.byte(self.pos + 1);
            match self.byte(self.pos) {
                b'`' => self.escape(),
                b'$' if following == b'(' => self.group(Group::Interpolation, depth),
                b'$' => self.variable(true),
                _ if here => {
                    if following == b'@' && matches!(self.byte(self.pos - 1), b'\n' | b'\r') {
                        self.emit(Part::QuoteEnd, self.pos + 2);
                        break;
                    }
                    self.pos += 1;
                }
                _ if following == delimiter => self.emit(Part::Escape, self.pos + 2),
                _ => {
                    self.single(Part::QuoteEnd);
                    break;
                }
            }
        }
        self.sink.close(self.pos);
    }

    pub(super) fn escape(&mut self) {
        let start = self.pos + 1;
        if start == self.source.len() {
            self.pos = start;
            return;
        }
        let mut end = ascii::next_char(self.source, start);
        if self.byte(start) == b'\r' && self.byte(end) == b'\n' {
            end += 1;
        } else if self.bytes()[start..].starts_with(b"u{") {
            let mut i = start + 2;
            while i < start + 8 && self.byte(i).is_ascii_hexdigit() {
                i += 1;
            }
            if i > start + 2 && self.byte(i) == b'}' {
                end = i + 1;
            }
        }
        self.emit(Part::Escape, end);
    }

    // A braced name may contain spaces or an escaped brace. Consume even a
    // truncated candidate once so repeated unclosed markers stay linear.
    fn braced_end(&self, mut at: usize, quoted: bool) -> usize {
        while at < self.source.len() {
            match self.byte(at) {
                b'}' | b'\n' | b'\r' => break,
                b'"' if quoted => break,
                b'`' => at = ascii::next_char(self.source, at + 1),
                _ => at += 1,
            }
        }
        at
    }

    pub(super) fn variable(&mut self, quoted: bool) {
        let start = self.pos;
        let dollar = self.byte(start) == b'$';
        let braced = dollar && self.byte(start + 1) == b'{';
        let name = start + 1 + usize::from(braced);
        let special = dollar && !braced && matches!(self.byte(name), b'$' | b'?' | b'^');
        let mut prefix = self.name_end(name);
        let mut end = if braced {
            self.braced_end(prefix, quoted)
        } else if special {
            name + 1
        } else {
            prefix
        };
        if !braced && prefix > name && self.byte(prefix) == b':' {
            let local = self.name_end(prefix + 1);
            if local > prefix + 1 {
                end = local;
            }
        }
        if end == name && !braced {
            self.pos += 1;
            return;
        }
        let scoped = prefix > name && prefix < end && self.byte(prefix) == b':';
        let class = if scoped || braced || !dollar {
            Variable::Named
        } else {
            words::variable(&self.source[name..end])
        };
        let closed = braced && self.byte(end) == b'}';
        end += usize::from(closed);
        // Zed captures only the variable. TextMate keeps the entire chain
        // under that variable's scope and nests a single member layer.
        let members = !quoted && self.has_member(end);
        if members {
            self.sink.open(Part::VariablePath(class), start);
        } else {
            self.sink.token(Part::VariablePath(class), start..end);
        }
        self.sink.token(Part::Variable, start..end);
        self.single(Part::Sigil);
        if braced {
            self.single(Part::OpenBrace);
        }
        if scoped {
            let role = if words::scope(&self.source[name..prefix]) {
                Part::Scope
            } else {
                prefix += 1;
                Part::Drive
            };
            self.sink.token(role, name..prefix);
        }
        if closed {
            self.sink.token(Part::CloseBrace, end - 1..end);
        }
        self.pos = end;
        if members {
            self.sink.open(Part::Members, end);
            while self.has_member(self.pos) {
                self.member(1);
            }
            self.sink.close(self.pos);
            self.sink.close(self.pos);
        }
    }

    fn has_member(&self, at: usize) -> bool {
        self.byte(at) == b'.'
            && (self.byte(at + 1).is_ascii_alphabetic()
                || self.byte(at + 1) == b'_'
                || self.byte(at + 1) >= 128)
    }

    pub(super) fn number(&mut self) {
        let start = self.pos;
        let hex = self.byte(start) == b'0' && matches!(self.byte(start + 1), b'x' | b'X');
        let binary = self.byte(start) == b'0' && matches!(self.byte(start + 1), b'b' | b'B');
        let mut end = if hex {
            self.digits(start + 2, u8::is_ascii_hexdigit)
        } else if binary {
            self.digits(start + 2, |b| matches!(b, b'0' | b'1'))
        } else {
            let mut at = self.digits(start, u8::is_ascii_digit);
            if self.byte(at) == b'.' && self.byte(at + 1).is_ascii_digit() {
                at = self.digits(at + 1, u8::is_ascii_digit);
            }
            if matches!(self.byte(at), b'e' | b'E') {
                let exp = at + 1 + usize::from(matches!(self.byte(at + 1), b'-' | b'+'));
                if self.byte(exp).is_ascii_digit() {
                    at = self.digits(exp, u8::is_ascii_digit);
                }
            }
            at
        };
        let lower = |i| self.byte(i).to_ascii_lowercase();
        if lower(end) == b'u' {
            end += 1;
        }
        if matches!(lower(end), b'l' | b'd' | b's' | b'y' | b'n') {
            end += 1;
        }
        let unit = matches!(lower(end), b'k' | b'm' | b'g' | b't' | b'p') && lower(end + 1) == b'b';
        self.pos = end + if unit { 2 } else { 0 };
        self.sink.token(Part::Number, start..self.pos);
        self.sink
            .token(if hex { Part::Hex } else { Part::Decimal }, start..end);
        if unit {
            self.sink.token(Part::Unit, end..self.pos);
        }
    }

    fn digits(&self, at: usize, predicate: impl Fn(&u8) -> bool) -> usize {
        let mut end = at;
        while let Some(b) = self.bytes().get(end) {
            if !predicate(b) && *b != b'_' {
                break;
            }
            end += 1;
        }
        end
    }
}
