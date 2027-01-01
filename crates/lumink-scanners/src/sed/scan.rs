mod regex;

use super::{Operand, Part, Sed};
use crate::{ascii, projection::Sink};

pub(super) fn scan(_: Sed, source: &str, sink: &mut impl Sink<Part>) {
    let script = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut scanner = Scanner {
        source,
        at: source.len() - script.len(),
        extended: extended_shebang(script),
        sink,
    };
    let start = scanner.at;
    while scanner.at < source.len() {
        let before = scanner.at;
        scanner.command(before == start);
        debug_assert!(scanner.at > before);
    }
}

fn extended_shebang(script: &str) -> bool {
    let Some(rest) = script.strip_prefix("#!") else {
        return false;
    };
    let mut words = rest[..ascii::line_end(rest.as_bytes())].split_ascii_whitespace();
    words.any(|arg| matches!(arg.rsplit('/').next(), Some("sed" | "gsed")))
        && words.any(|arg| {
            arg == "--regexp-extended"
                || arg
                    .strip_prefix('-')
                    .is_some_and(|flags| !flags.starts_with('-') && flags.contains(['E', 'r']))
        })
}

struct Scanner<'src, 'out, S> {
    source: &'src str,
    at: usize,
    extended: bool,
    sink: &'out mut S,
}

impl<S: Sink<Part>> Scanner<'_, '_, S> {
    #[inline]
    fn rest(&self) -> &[u8] {
        &self.source.as_bytes()[self.at..]
    }

    #[inline]
    fn peek(&self) -> Option<u8> {
        self.rest().first().copied()
    }

    #[inline]
    fn emit(&mut self, role: Part, len: usize) {
        self.sink.token(role, self.at..self.at + len);
        self.at += len;
    }

    fn blanks(&mut self) {
        self.at += ascii::skip_spaces(self.rest());
    }

    fn number(&mut self, role: Part) {
        let n = self
            .rest()
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count();
        if n > 0 {
            self.emit(role, n);
        }
    }

    fn command(&mut self, first: bool) {
        let before = self.at;
        self.blanks();
        if self.peek() == Some(b'#') {
            self.comment(before, first && self.at == before);
            return;
        }
        self.address_clause();
        let Some(verb) = self.peek() else { return };
        match verb {
            b'\n' | b'\r' => self.at += 1,
            b';' => self.emit(Part::Separator, 1),
            b'{' | b'}' => self.emit(Part::Block, 1),
            b'#' => self.comment(self.at, false),
            b's' | b'y' => {
                self.emit(Part::Command, 1);
                self.edit(verb == b's');
            }
            b'a' | b'i' | b'c' | b'e' => {
                self.emit(Part::Command, 1);
                self.blanks();
                if self.peek() == Some(b'\\') {
                    self.emit(Part::TextStart, 1 + newline_len(&self.rest()[1..]));
                }
                self.operand(Operand::Text, None);
            }
            b'r' | b'R' | b'w' | b'W' => {
                self.emit(Part::Command, 1);
                self.filename(Part::Filename);
            }
            b':' | b'b' | b't' | b'T' | b'v' => {
                let (command, arg) = match verb {
                    b':' => (Part::LabelMarker, Part::Label),
                    b'v' => (Part::Command, Part::Version),
                    _ => (Part::Branch, Part::Label),
                };
                self.emit(command, 1);
                self.blanks();
                let len = self
                    .rest()
                    .iter()
                    .take_while(|&&c| !c.is_ascii_whitespace() && !matches!(c, b';' | b'}' | b'#'))
                    .count();
                self.emit(arg, len);
            }
            b'l' | b'q' | b'Q' => {
                self.emit(Part::Command, 1);
                self.blanks();
                self.number(Part::AddressNumber);
            }
            b'=' | b'd' | b'D' | b'F' | b'g' | b'G' | b'h' | b'H' | b'n' | b'N' | b'p' | b'P'
            | b'x' | b'z' => self.emit(Part::Command, 1),
            // Don't reinterpret the letters of an unrecognized word as verbs.
            _ => {
                self.at += self
                    .rest()
                    .iter()
                    .take_while(|&&c| !matches!(c, b';' | b'}' | b'#' | b'\r' | b'\n'))
                    .count();
            }
        }
    }

    fn comment(&mut self, before: usize, first: bool) {
        let hash = self.at;
        let end = hash + ascii::line_end(self.rest());
        self.sink.token(Part::CommentLine, before..end);
        if first && self.rest().starts_with(b"#n") {
            self.emit(Part::Directive, 2);
        } else {
            self.emit(Part::Comment, end - hash);
        }
        self.sink.token(Part::CommentMarker, hash..hash + 1);
        if self.at < end {
            self.emit(Part::Comment, end - self.at);
        }
    }

    fn address_clause(&mut self) {
        if self.address() {
            self.blanks();
            if self.peek() == Some(b',') {
                self.emit(Part::Range, 1);
                self.blanks();
                if matches!(self.peek(), Some(b'+' | b'~')) {
                    self.step();
                } else {
                    self.address();
                }
                self.blanks();
            }
        }
        if self.peek() == Some(b'!') {
            self.emit(Part::Negation, 1);
            self.blanks();
        }
    }

    fn step(&mut self) {
        self.emit(Part::Step, 1);
        self.blanks();
        self.number(Part::AddressNumber);
    }

    fn address(&mut self) -> bool {
        match self.peek() {
            Some(b'0'..=b'9') => {
                self.number(Part::AddressNumber);
                self.blanks();
                if self.peek() == Some(b'~') {
                    self.step();
                }
            }
            Some(b'$') => self.emit(Part::LastLine, 1),
            Some(b'/' | b'\\') => {
                let escaped = usize::from(self.peek() == Some(b'\\'));
                let Some(&delimiter) = self.rest().get(escaped) else {
                    self.emit(Part::Delimiter, 1);
                    return true;
                };
                if !delimiter.is_ascii() || matches!(delimiter, b'\r' | b'\n') {
                    self.emit(Part::Delimiter, 1);
                    return true;
                }
                if escaped == 1 {
                    // Tree-sitter selects the full opener. TextMate gives
                    // the prefix and the chosen delimiter separate ranges.
                    self.sink.token(Part::AddressStart, self.at..self.at + 2);
                    self.emit(Part::DelimiterByte, 1);
                    self.emit(Part::DelimiterByte, 1);
                } else {
                    self.emit(Part::Delimiter, 1);
                }
                if self.pattern(Part::AddressPattern, delimiter) {
                    self.flags(true);
                }
            }
            _ => return false,
        }
        true
    }

    // A filename extends to the next physical line break, even after s///w.
    fn filename(&mut self, part: Part) {
        self.blanks();
        self.emit(part, ascii::line_end(self.rest()));
    }

    fn edit(&mut self, substitute: bool) {
        let Some(delimiter) = self.peek() else { return };
        if !delimiter.is_ascii() || matches!(delimiter, b'\r' | b'\n') {
            return;
        }
        self.emit(Part::Delimiter, 1);
        if !substitute {
            if self.operand(Operand::Translation, Some(delimiter)) {
                self.operand(Operand::Translation, Some(delimiter));
            }
            return;
        }
        if self.pattern(Part::SearchPattern, delimiter)
            && self.operand(Operand::Replacement, Some(delimiter))
        {
            self.flags(false);
        }
    }

    // TextMate selects contiguous flags together. Zed keeps the numbers,
    // individual modifiers and the optional write target distinct.
    fn flags(&mut self, address: bool) {
        loop {
            self.blanks();
            let start = self.at;
            self.sink.open(Part::Flags, start);
            while let Some(b) = self.peek() {
                if matches!(b, b'I' | b'M')
                    || (!address && matches!(b, b'g' | b'p' | b'i' | b'm' | b'e'))
                {
                    self.emit(Part::Flag, 1);
                } else if !address && b.is_ascii_digit() {
                    self.number(Part::Occurrence);
                } else {
                    break;
                }
            }
            if !address && self.peek() == Some(b'w') {
                self.emit(Part::Flag, 1);
                self.filename(Part::WriteFilename);
            }
            self.sink.close(self.at);
            if self.at == start || !matches!(self.peek(), Some(b' ' | b'\t')) {
                return;
            }
        }
    }

    fn close_field(&mut self, delimiter: Option<u8>) -> bool {
        self.sink.close(self.at);
        if delimiter.is_some() && self.peek() == delimiter {
            self.emit(Part::Delimiter, 1);
            true
        } else {
            false
        }
    }

    fn operand(&mut self, kind: Operand, delimiter: Option<u8>) -> bool {
        self.sink.open(Part::Body(kind), self.at);
        let mut start = self.at;
        while let Some(b) = self.peek() {
            if Some(b) == delimiter || matches!(b, b'\r' | b'\n') {
                break;
            }
            if b != b'\\' && (kind != Operand::Replacement || b != b'&') {
                self.at += 1;
                continue;
            }
            self.sink.token(Part::Text, start..self.at);
            if b == b'&' {
                self.emit(Part::WholeMatch, 1);
            } else {
                let next = self
                    .rest()
                    .get(1)
                    .copied()
                    .filter(|&byte| Some(byte) != delimiter);
                let role = match (kind, next) {
                    (Operand::Replacement, Some(b'0'..=b'9')) => Part::Reference,
                    (Operand::Replacement, Some(b'L' | b'l' | b'U' | b'u' | b'E')) => {
                        Part::CaseConversion
                    }
                    _ => Part::Escape,
                };
                self.escape(role, delimiter);
            }
            start = self.at;
        }
        self.sink.token(Part::Text, start..self.at);
        self.close_field(delimiter)
    }

    // A quoted delimiter always wins over numeric and control escapes.
    fn escape(&mut self, role: Part, delimiter: Option<u8>) {
        let bytes = self.rest();
        let Some(&next) = bytes.get(1) else {
            self.emit(role, 1);
            return;
        };
        let newline = newline_len(&bytes[1..]);
        if newline != 0 {
            self.emit(Part::Continuation, 1 + newline);
            return;
        }
        let len = match next {
            b if Some(b) == delimiter => 2,
            b'x' | b'o' | b'd' => {
                let (limit, radix) = match next {
                    b'x' => (2, 16),
                    b'o' => (3, 8),
                    _ => (3, 10),
                };
                2 + bytes[2..]
                    .iter()
                    .take(limit)
                    .take_while(|&&c| Some(c) != delimiter && (c as char).is_digit(radix))
                    .count()
            }
            b'c' if bytes
                .get(2)
                .is_some_and(|&c| Some(c) != delimiter && !matches!(c, b'\r' | b'\n')) =>
            {
                ascii::next_char(self.source, self.at + 2) - self.at
            }
            _ => ascii::next_char(self.source, self.at + 1) - self.at,
        };
        self.emit(role, len);
    }
}

fn newline_len(rest: &[u8]) -> usize {
    match rest {
        [b'\r', b'\n', ..] => 2,
        [b'\r' | b'\n', ..] => 1,
        _ => 0,
    }
}
