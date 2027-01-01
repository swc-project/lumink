//! Scan each pattern once. Group delimiters are individual tokens, so
//! deeply nested expressions need neither recursion nor a group stack.

use super::{Part, Scanner, Sink, ascii};

impl<S: Sink<Part>> Scanner<'_, '_, S> {
    pub(super) fn pattern(&mut self, parent: Part, delimiter: u8) -> bool {
        self.sink.open(parent, self.at);
        let mut branch = self.at;
        while let Some(b) = self.peek() {
            if b == delimiter || matches!(b, b'\r' | b'\n') {
                break;
            }
            match b {
                b'[' => self.set(),
                b'\\' => {
                    let starts_branch = !self.extended
                        && matches!(self.rest().get(1), Some(b'(' | b'|'))
                        && self.rest()[1] != delimiter;
                    self.quoted(delimiter);
                    if starts_branch {
                        branch = self.at;
                    }
                }
                b'.' => self.character_operator(Part::Wildcard, 1),
                // In BRE these are literals away from a branch boundary.
                b'^' if self.extended || self.at == branch => self.emit(Part::Anchor, 1),
                b'$' if self.extended || ends_branch(&self.rest()[1..], delimiter) => {
                    self.emit(Part::Anchor, 1);
                }
                b'*' if !self.extended && matches!(&self.source[branch..self.at], "" | "^") => {
                    self.character();
                }
                b'*' => self.emit(Part::Quantifier, 1),
                b'(' | b')' | b'+' | b'?' | b'|' | b'{' if self.extended => {
                    self.operator(b, delimiter);
                }
                _ => self.character(),
            }
        }
        self.close_field(Some(delimiter))
    }

    fn character(&mut self) {
        self.emit(
            Part::Character,
            ascii::next_char(self.source, self.at) - self.at,
        );
    }

    fn character_operator(&mut self, role: Part, len: usize) {
        if !S::SCOPES {
            self.sink.token(Part::RegexOperator, self.at..self.at + len);
        }
        self.emit(role, len);
    }

    fn quoted(&mut self, delimiter: u8) {
        match self.rest().get(1).copied() {
            Some(b) if b == delimiter => self.emit(Part::RegexEscape, 2),
            Some(b @ (b'(' | b')' | b'+' | b'?' | b'|' | b'{')) if !self.extended => {
                self.operator(b, delimiter);
            }
            Some(b'1'..=b'9') => self.emit(Part::Backreference, 2),
            Some(b'w' | b'W' | b's' | b'S') => self.character_operator(Part::Shorthand, 2),
            Some(b'b' | b'B' | b'<' | b'>' | b'\'' | b'`') => self.emit(Part::Anchor, 2),
            _ => self.escape(Part::RegexEscape, Some(delimiter)),
        }
    }

    fn operator(&mut self, byte: u8, delimiter: u8) {
        // The same grouping, alternation and interval operators use a
        // backslash prefix in basic mode and bare punctuation in extended.
        let width = if self.extended { 1 } else { 2 };
        let role = match byte {
            b'(' | b')' => Part::Group,
            b'|' => Part::Alternation,
            b'{' if self.interval(width, delimiter) => return,
            b'{' if self.extended => Part::Character,
            b'{' => Part::RegexEscape,
            _ => Part::Quantifier,
        };
        self.emit(role, width);
    }

    // Only inspect the digits and optional comma before committing to an
    // interval. An unfinished one must not consume the next field delimiter.
    fn interval(&mut self, width: usize, delimiter: u8) -> bool {
        let bytes = self.rest();
        let digits = |at: usize| {
            bytes[at..]
                .iter()
                .take_while(|&&c| c != delimiter && c.is_ascii_digit())
                .count()
        };
        let left = digits(width);
        let comma = bytes.get(width + left) == Some(&b',') && delimiter != b',';
        let right = if comma { digits(width + left + 1) } else { 0 };
        let end = width + left + usize::from(comma) + right;
        let close: &[u8] = if self.extended { b"}" } else { b"\\}" };
        if left + right == 0 || delimiter == b'}' || !bytes[end..].starts_with(close) {
            return false;
        }
        self.sink
            .token(Part::Interval, self.at..self.at + end + width);
        self.emit(Part::Bracket, width);
        self.emit(Part::Count, left);
        if comma {
            self.emit(Part::Comma, 1);
            self.emit(Part::Count, right);
        }
        self.emit(Part::Bracket, width);
        true
    }

    // A separator inside a bracket expression is data. A leading ']' is
    // also literal, even when a leading caret negates the set.
    fn set(&mut self) {
        self.sink.open(Part::Set, self.at);
        self.emit(Part::Bracket, 1);
        if self.peek() == Some(b'^') {
            self.emit(Part::SetOperator, 1);
        }
        let mut first = true;
        while let Some(b) = self.peek() {
            match b {
                b'\r' | b'\n' => break,
                b']' if !first => {
                    self.emit(Part::Bracket, 1);
                    break;
                }
                b'[' if matches!(self.rest().get(1), Some(b':' | b'=' | b'.')) => self.class(),
                b'\\' => self.escape(Part::Escape, None),
                b'-' if !first
                    && !matches!(self.rest().get(1), None | Some(b']' | b'\n' | b'\r')) =>
                {
                    self.emit(Part::SetOperator, 1);
                }
                _ => self.character(),
            }
            first = false;
        }
        self.sink.close(self.at);
    }

    // POSIX character classes, collating symbols and equivalence classes.
    fn class(&mut self) {
        let marker = self.rest()[1];
        self.emit(Part::Bracket, 1);
        self.emit(Part::ClassMarker, 1);
        let name = self.rest();
        let len = memchr::memchr3(b']', b'\r', b'\n', name).unwrap_or(name.len());
        if len != 0 && name[len - 1] == marker && name.get(len) == Some(&b']') {
            self.emit(Part::ClassName, len - 1);
            self.emit(Part::ClassMarker, 1);
            self.emit(Part::Bracket, 1);
        } else {
            self.emit(Part::ClassName, len);
        }
    }
}

fn ends_branch(rest: &[u8], delimiter: u8) -> bool {
    match rest {
        [] | [b'\r' | b'\n', ..] => true,
        [b, ..] if *b == delimiter => true,
        [b'\\', b @ (b')' | b'|'), ..] => *b != delimiter,
        _ => false,
    }
}
