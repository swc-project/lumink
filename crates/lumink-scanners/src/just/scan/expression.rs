use super::{Part, Quote, Scanner, Sink, ascii, name, starts_name};
use memchr::{memchr, memchr3, memmem};

// Nested brackets in an expression need only a counter. The recursion is
// limited to format strings that contain still more format strings.
const MAX_FORMAT_DEPTH: u8 = 24;

#[derive(Clone, Copy)]
pub(super) enum End {
    Line,
    Value,
    Paren,
    Interpolation,
}

impl<S: Sink<Part>> Scanner<'_, '_, S> {
    pub(super) fn expression(&mut self, end: End, depth: u8) {
        let mut nesting = 0usize;
        while self.pos < self.source.len() {
            let bytes = self.rest().as_bytes();
            let byte = bytes[0];
            if nesting == 0 {
                match end {
                    End::Value if matches!(byte, b' ' | b'\t' | b'#' | b':' | b']' | b',') => {
                        return;
                    }
                    End::Line | End::Value if matches!(byte, b'\n' | b'\r') => return,
                    End::Paren if byte == b')' => {
                        self.take(Part::Bracket, 1);
                        return;
                    }
                    End::Interpolation if bytes.starts_with(b"}}") => return,
                    _ => (),
                }
            }
            match byte {
                b' ' | b'\t' => self.skip(),
                b'\n' | b'\r' => {
                    let newline = self.pos;
                    self.newline();
                    // Unfinished substitutions and grouped expressions
                    // should not consume the next top-level declaration.
                    let line = self.rest().strip_prefix('@').unwrap_or(self.rest());
                    if line.as_bytes().first().is_some_and(|&b| starts_name(b))
                        && line[name(line).len()..]
                            .trim_start_matches([' ', '\t'])
                            .starts_with(':')
                    {
                        self.pos = newline;
                        return;
                    }
                }
                b'#' => self.line(Part::Comment),
                b'\\' if matches!(bytes.get(1), Some(b'\r' | b'\n')) => {
                    self.pos += 1;
                    self.newline();
                }
                b'(' | b'[' | b'{' => {
                    nesting += 1;
                    self.take(Part::Bracket, 1);
                }
                b')' | b']' | b'}' => {
                    nesting = nesting.saturating_sub(1);
                    self.take(Part::Bracket, 1);
                }
                b'\'' | b'"' => self.string(false, depth),
                b'f' | b'x' if matches!(bytes.get(1), Some(b'\'' | b'"')) => {
                    self.string(true, depth);
                }
                b'`' => self.external(),
                b',' => self.take(Part::Comma, 1),
                b':' if bytes.starts_with(b":=") => self.take(Part::Assign, 2),
                b'&' if bytes.starts_with(b"&&") => self.take(Part::And, 2),
                b'|' if bytes.starts_with(b"||") => self.take(Part::Or, 2),
                b'=' | b'!' if matches!(bytes.get(1), Some(b'=' | b'~')) => {
                    self.take(Part::Comparison, 2);
                }
                b'=' => self.take(Part::Default, 1),
                b'!' | b'?' | b'*' => self.take(Part::Operator, 1),
                b'+' => self.take(Part::Concat, if bytes.starts_with(b"++") { 2 } else { 1 }),
                b'/' => self.take(Part::Join, 1),
                b'0'..=b'9' => {
                    let n = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
                    self.take(Part::InvalidNumber, n);
                }
                b if starts_name(b) => {
                    let word = name(self.rest());
                    let call = bytes.get(word.len()) == Some(&b'(');
                    self.take(super::words::value(word, call), word.len());
                }
                _ => self.pos = ascii::next_char(self.source, self.pos),
            }
        }
    }

    pub(super) fn interpolation(&mut self, depth: u8) {
        if self.rest().starts_with("{{{{") {
            self.take(Part::Escape, 4);
            return;
        }
        self.sink.open(Part::Interpolation, self.pos);
        self.take(Part::InterpolationMark, 2);
        self.expression(End::Interpolation, depth);
        if self.rest().starts_with("}}") {
            self.take(Part::InterpolationMark, 2);
        }
        self.sink.close(self.pos);
    }

    fn string(&mut self, prefixed: bool, depth: u8) {
        let format = prefixed && self.byte() == b'f' && depth < MAX_FORMAT_DEPTH;
        let start = self.pos + usize::from(prefixed);
        let byte = self.source.as_bytes()[start];
        let triple = self.source.as_bytes()[start..].starts_with(&[byte; 3]);
        let len = if triple { 3 } else { 1 };
        let quote = Quote {
            raw: byte == b'\'',
            triple,
        };
        self.sink.open(Part::Quoted(quote), self.pos);
        if prefixed {
            self.take(Part::Expansion, 1);
        }
        self.take(Part::QuoteStart(quote), len);
        // Disable unnecessary sentinels for raw and unformatted strings.
        let escape = if quote.raw { byte } else { b'\\' };
        let brace = if format { b'{' } else { byte };
        loop {
            let Some(offset) = memchr3(byte, escape, brace, self.rest().as_bytes()) else {
                self.pos = self.source.len();
                break;
            };
            self.pos += offset;
            match self.byte() {
                b'\\' => self.escape(),
                b'{' if self.rest().starts_with("{{") => self.interpolation(depth + 1),
                b'{' => self.pos += 1,
                _ if !triple || self.rest().as_bytes().starts_with(&[byte; 3]) => {
                    self.pos += len;
                    break;
                }
                _ => self.pos += 1,
            }
        }
        self.sink.close(self.pos);
    }

    fn escape(&mut self) {
        let start = self.pos;
        if self.rest().starts_with("\\u{") {
            self.pos += 3;
            while self.byte().is_ascii_hexdigit() {
                self.pos += 1;
            }
            self.pos += usize::from(self.byte() == b'}');
        } else {
            self.pos += 1;
            if !self.newline() {
                self.pos = ascii::next_char(self.source, self.pos);
            }
        }
        self.sink.token(Part::Escape, start..self.pos);
    }

    fn external(&mut self) {
        let triple = self.rest().starts_with("```");
        let len = if triple { 3 } else { 1 };
        self.sink.open(Part::External, self.pos);
        self.take(Part::Backtick, len);
        let bytes = self.rest().as_bytes();
        let end = if triple {
            memmem::find(bytes, b"```")
        } else {
            memchr(b'`', bytes)
        };
        let stop = self.pos + end.unwrap_or(bytes.len());
        self.command(self.shell, self.pos..stop, &[]);
        self.pos = stop;
        if end.is_some() {
            self.take(Part::Backtick, len);
        }
        self.sink.close(self.pos);
    }
}
