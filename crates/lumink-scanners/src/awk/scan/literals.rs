use swc_next_simd::memchr::AsciiByteSet;

use super::{Part, Scanner, Sink, ascii};

// A dot without fractional digits is allowed (1.e2). Underscores begin an
// adjacent name, so the shared code scanner's digit separators do not apply.
pub(super) fn number_len(bytes: &[u8]) -> usize {
    if matches!(bytes, [b'0', b'x' | b'X', digit, ..] if digit.is_ascii_hexdigit()) {
        return 2 + bytes[2..]
            .iter()
            .take_while(|b| b.is_ascii_hexdigit())
            .count();
    }
    let digits = |at: usize| {
        bytes[at..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count()
    };
    let mut end = digits(0);
    if bytes.get(end) == Some(&b'.') {
        end += 1 + digits(end + 1);
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let exponent = end + 1 + usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        let len = digits(exponent);
        if len > 0 {
            end = exponent + len;
        }
    }
    end
}

impl<S: Sink<Part>> Scanner<'_, '_, S> {
    pub(super) fn number(&mut self) {
        self.take(Part::Number, number_len(self.rest()));
    }

    pub(super) fn string(&mut self) {
        const STOP: AsciiByteSet = AsciiByteSet::new(b"\"\\\r\n");
        self.sink.open(Part::String, self.at);
        self.take(Part::QuoteBegin, 1);
        loop {
            let bytes = self.rest();
            self.at += STOP.find(bytes).unwrap_or(bytes.len());
            match self.rest() {
                [b'"', ..] => {
                    self.take(Part::QuoteEnd, 1);
                    break;
                }
                [b'\\', ..] => {
                    let end = escaped_end(self.source, self.at);
                    self.take(Part::Escape, end - self.at);
                }
                _ => break,
            }
        }
        self.sink.close(self.at);
    }

    pub(super) fn regexp(&mut self) {
        const STOP: AsciiByteSet = AsciiByteSet::new(b"/\\[\r\n");
        self.sink.open(Part::Regexp, self.at);
        self.take(Part::SlashBegin, 1);
        let start = self.at;
        loop {
            let bytes = self.rest();
            self.at += STOP.find(bytes).unwrap_or(bytes.len());
            match self.rest() {
                [b'\\', ..] => self.at = escaped_end(self.source, self.at),
                [b'[', ..] => self.class(),
                _ => break,
            }
        }
        self.sink.token(Part::RegexpBody, start..self.at);
        if self.rest().starts_with(b"/") {
            self.take(Part::SlashEnd, 1);
        }
        self.sink.close(self.at);
    }

    // A leading ] is literal. A POSIX class, collating symbol or equivalence
    // class has a second terminator inside the bracket expression.
    fn class(&mut self) {
        const STOP: AsciiByteSet = AsciiByteSet::new(b"[]\\\r\n");
        self.at += 1;
        self.at += usize::from(self.rest().starts_with(b"^"));
        self.at += usize::from(self.rest().starts_with(b"]"));
        let mut marker = None;
        loop {
            let bytes = self.rest();
            self.at += STOP.find(bytes).unwrap_or(bytes.len());
            match self.rest() {
                [b'\\', ..] => self.at = escaped_end(self.source, self.at),
                [b'[', m @ (b':' | b'.' | b'='), ..] => {
                    marker = Some(*m);
                    self.at += 2;
                }
                [b'[', ..] => self.at += 1,
                [b']', ..] => {
                    let previous = self.source.as_bytes()[self.at - 1];
                    self.at += 1;
                    if marker.take() != Some(previous) {
                        break;
                    }
                }
                _ => break,
            }
        }
    }
}

fn escaped_end(source: &str, at: usize) -> usize {
    let tail = &source.as_bytes()[at + 1..];
    let extra = match tail {
        [b'\r', b'\n', ..] => 2,
        [b'0'..=b'7', ..] => tail
            .iter()
            .take(3)
            .take_while(|&&c| matches!(c, b'0'..=b'7'))
            .count(),
        [b'x' | b'u', digits @ ..] => {
            let width = if tail[0] == b'x' { 2 } else { 8 };
            1 + digits
                .iter()
                .take(width)
                .take_while(|c| c.is_ascii_hexdigit())
                .count()
        }
        _ => return ascii::next_char(source, at + 1),
    };
    at + 1 + extra
}
