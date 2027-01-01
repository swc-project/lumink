use memchr::{memchr2, memchr3};

use crate::{code, projection::Sink};

use super::{
    Fragment as F, closer,
    scan::{MAX_DEPTH, Scanner},
};

impl<S: Sink<F>> Scanner<'_, S> {
    pub(super) fn quoted(&mut self, quote: u8, depth: u8) {
        let kind = match quote {
            b'\'' => F::Single,
            b'"' => F::Double,
            b'/' => F::Regex,
            _ => F::CommandString,
        };
        self.literal(kind, 1, quote, quote != b'\'', depth);
    }

    pub(super) fn percent_literal(&mut self, operand: bool, depth: u8) -> bool {
        let Some(&marker) = self.bytes.get(self.at + 1) else {
            return false;
        };
        let (kind, prefix) = match marker {
            b'q' => (F::PercentString, 2),
            b'Q' => (F::PercentInterpolated, 2),
            b'x' => (F::PercentInterpolated, 2),
            b'r' => (F::Regex, 2),
            b'w' => (F::Words, 2),
            b'W' => (F::WordsInterpolated, 2),
            b'i' | b'I' => (F::Symbols, 2),
            b's' => (F::Symbol, 2),
            _ if operand => (F::PercentInterpolated, 1),
            _ => return false,
        };
        let Some(&open) = self.bytes.get(self.at + prefix) else {
            return false;
        };
        if !open.is_ascii_punctuation() || open == b'\\' {
            return false;
        }
        let interpolate = !matches!(marker, b'q' | b'w' | b'i' | b's');
        self.literal(kind, prefix + 1, open, interpolate, depth);
        true
    }

    fn literal(&mut self, kind: F, width: usize, open: u8, interpolate: bool, depth: u8) {
        let close = if open == b'<' {
            b'>'
        } else {
            closer(open).unwrap_or(open)
        };
        let (left, right) = match kind {
            F::Regex => (F::RegexMark, F::RegexMark),
            F::Words | F::WordsInterpolated | F::Symbols => (F::ArrayStart, F::ArrayEnd),
            _ => (F::StringStart, F::StringEnd),
        };
        self.sink.open(kind, self.at);
        self.take(left, self.at + width);
        let mut nested = 0usize;
        while self.at < self.bytes.len() {
            if open == close {
                // Most strings only need a search for a quote, escape or
                // interpolation. Percent strings can nest their delimiters.
                let delta = if interpolate {
                    memchr3(close, b'\\', b'#', self.rest())
                } else {
                    memchr2(close, b'\\', self.rest())
                };
                let Some(delta) = delta else {
                    self.at = self.bytes.len();
                    break;
                };
                self.at += delta;
            }
            let byte = self.bytes[self.at];
            if byte == close && nested == 0 {
                let mut end = self.at + 1;
                if matches!(kind, F::Regex) {
                    while matches!(
                        self.bytes.get(end),
                        Some(b'i' | b'm' | b'x' | b'o' | b'n' | b'e' | b's' | b'u')
                    ) {
                        end += 1;
                    }
                }
                self.take(right, end);
                break;
            }
            if byte == b'\\' {
                let end = code::escaped_end(self.source, self.at);
                if interpolate
                    || self
                        .bytes
                        .get(self.at + 1)
                        .is_some_and(|b| [open, close, b'\\'].contains(b))
                {
                    self.take(F::Escape, end);
                } else {
                    self.at = end;
                }
            } else if byte == b'#'
                && interpolate
                && depth < MAX_DEPTH
                && self.rest().starts_with(b"#{")
            {
                self.interpolation(depth + 1);
            } else if byte == b'#'
                && interpolate
                && matches!(self.bytes.get(self.at + 1), Some(b'@' | b'$'))
            {
                let start = self.at;
                self.at += 1;
                self.variable(start);
            } else {
                if byte == open {
                    nested += 1;
                } else if byte == close {
                    nested -= 1;
                }
                self.at += 1;
            }
        }
        self.sink.close(self.at);
    }

    fn interpolation(&mut self, depth: u8) {
        self.sink.open(F::Interpolation, self.at);
        self.take(F::BeginInterpolation, self.at + 2);
        self.sink.open(F::EmbeddedRuby, self.at);
        self.code(Some(b'}'), depth);
        self.sink.close(self.at);
        if self.rest().starts_with(b"}") {
            self.take(F::EndInterpolation, self.at + 1);
        }
        self.sink.close(self.at);
    }
}
