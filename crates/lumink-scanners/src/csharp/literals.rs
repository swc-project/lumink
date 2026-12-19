//! Only interpolation re-enters the expression scanner. Nested string
//! prefixes retain their own quote and brace widths.

use memchr::{memchr, memchr_iter, memchr2, memchr3};

use super::{Directive, Part, Sink, Word, scan::Scanner};
use crate::{ascii, code};

const MAX_INTERPOLATION_DEPTH: u8 = 24;

#[derive(Clone, Copy)]
enum Literal {
    Char,
    Ordinary,
    Verbatim,
    Raw(usize),
}

impl Literal {
    fn next_stop(self, bytes: &[u8], interpolate: bool) -> usize {
        if matches!(self, Self::Verbatim | Self::Raw(_)) {
            return if interpolate {
                memchr2(b'"', b'{', bytes)
            } else {
                memchr(b'"', bytes)
            }
            .unwrap_or(bytes.len());
        }
        let quote = if matches!(self, Self::Char) {
            b'\''
        } else {
            b'"'
        };
        // Bound the line search by the next candidate so a long line of
        // short strings or many adjacent holes isn't repeatedly scanned.
        let stop = memchr3(quote, b'\\', if interpolate { b'{' } else { b'\n' }, bytes)
            .unwrap_or(bytes.len());
        ascii::line_end(&bytes[..stop])
    }
}

fn run(bytes: &[u8], byte: u8) -> usize {
    bytes.iter().take_while(|&&b| b == byte).count()
}

impl<S: Sink<Part>> Scanner<'_, '_, S> {
    pub(super) fn string(&mut self, start: usize, depth: u8) -> usize {
        let bytes = self.bytes;
        let mut at = start;
        let mut verbatim = bytes[at] == b'@';
        at += usize::from(verbatim);
        let dollars = run(&bytes[at..], b'$');
        at += dollars;
        if !verbatim && bytes.get(at) == Some(&b'@') {
            at += 1;
            verbatim = true;
        }
        let character = bytes.get(at) == Some(&b'\'') && start == at;
        if !character && bytes.get(at) != Some(&b'"') {
            return at;
        }

        let quote = at;
        let raw = !verbatim && bytes[quote..].starts_with(b"\"\"\"");
        let literal = if character {
            Literal::Char
        } else if verbatim {
            Literal::Verbatim
        } else if raw {
            Literal::Raw(run(&bytes[quote..], b'"'))
        } else {
            Literal::Ordinary
        };
        at += match literal {
            Literal::Raw(width) => width,
            _ => 1,
        };
        self.out.open(
            if character {
                Part::Character
            } else {
                Part::String
            },
            start,
        );
        self.out.token(
            if character {
                Part::OpenChar
            } else {
                Part::OpenString
            },
            start..at,
        );
        if dollars > 0 {
            self.out.token(Part::StringPrefix, start..quote);
            if raw {
                self.out.token(Part::RawQuotes, quote..at);
            }
        }

        let interpolate = dollars > 0 && depth < MAX_INTERPOLATION_DEPTH;
        loop {
            at += literal.next_stop(&bytes[at..], interpolate);
            match bytes.get(at) {
                None | Some(b'\r' | b'\n') => break,
                Some(b'\\') => {
                    let end = self.escape_end(at);
                    self.out.token(Part::Escape, at..end);
                    at = end;
                }
                Some(b'{') => {
                    let count = run(&bytes[at..], b'{');
                    at += count;
                    if count < dollars || !raw && count.is_multiple_of(2) {
                        continue;
                    }
                    self.out.open(Part::Interpolation, at - dollars);
                    self.out.token(Part::OpenHole, at - dollars..at);
                    at = self.tokens(at, dollars, depth + 1);
                    if bytes.get(at) == Some(&b'}') {
                        self.out.token(Part::CloseHole, at..at + dollars);
                        at += dollars;
                    }
                    self.out.close(at);
                }
                _ => {
                    let width = match literal {
                        Literal::Verbatim if bytes[at..].starts_with(b"\"\"") => {
                            self.out.token(Part::DoubleQuote, at..at + 2);
                            at += 2;
                            continue;
                        }
                        Literal::Raw(width) => {
                            let count = run(&bytes[at..], b'"');
                            if count < width {
                                at += count;
                                continue;
                            }
                            width
                        }
                        _ => 1,
                    };
                    let part = if character {
                        Part::CloseChar
                    } else {
                        Part::CloseString
                    };
                    self.out.token(part, at..at + width);
                    if raw && dollars > 0 {
                        self.out.token(Part::RawQuotes, at..at + width);
                    }
                    at += width;
                    if !character && dollars == 0 && bytes[at..].starts_with(b"u8") {
                        at += 2;
                    }
                    break;
                }
            }
        }
        self.out.close(at);
        at
    }

    fn escape_end(&self, start: usize) -> usize {
        let count = match self.bytes.get(start + 1) {
            Some(b'\r' | b'\n') | None => return start + 1,
            Some(b'x' | b'u') => 4,
            Some(b'U') => 8,
            _ => return code::escaped_end(self.text, start),
        };
        start
            + 2
            + self.bytes[start + 2..]
                .iter()
                .take(count)
                .take_while(|b| b.is_ascii_hexdigit())
                .count()
    }

    pub(super) fn number(&mut self, start: usize) -> usize {
        let bytes = self.bytes;
        let end = match bytes.get(start..start + 2) {
            Some(b"0o" | b"0O") => start + 1,
            _ => code::number_end(bytes, start, false),
        };
        let (prefix, digits) = match bytes.get(start..start + 2).filter(|_| end > start + 2) {
            Some(b"0x" | b"0X") => (Some(Part::HexPrefix), Part::Hex),
            Some(b"0b" | b"0B") => (Some(Part::BinaryPrefix), Part::Binary),
            _ => (None, Part::Decimal),
        };
        let mut tail = end;
        match bytes.get(end) {
            Some(b'u' | b'U') => {
                tail += 1 + usize::from(matches!(bytes.get(end + 1), Some(b'l' | b'L')))
            }
            Some(b'l' | b'L') => {
                tail += 1 + usize::from(matches!(bytes.get(end + 1), Some(b'u' | b'U')))
            }
            Some(b'f' | b'F' | b'd' | b'D' | b'm' | b'M') if prefix.is_none() => tail += 1,
            _ => {}
        }
        self.out.token(Part::Number, start..tail);
        if let Some(prefix) = prefix {
            self.out.token(prefix, start..start + 2);
            self.digits(digits, start + 2, end);
        } else {
            let mut at = start;
            while let Some(offset) = memchr3(b'.', b'e', b'E', &bytes[at..end]) {
                self.digits(digits, at, at + offset);
                at += offset;
                let part = if bytes[at] == b'.' {
                    Part::Point
                } else {
                    Part::Exponent
                };
                self.out.token(part, at..at + 1);
                at += 1;
                if at < end && matches!(bytes[at], b'-' | b'+') {
                    self.out.token(Part::ExponentSign, at..at + 1);
                    at += 1;
                }
            }
            self.digits(digits, at, end);
        }
        self.out.token(Part::Suffix, end..tail);
        tail
    }

    fn digits(&mut self, part: Part, start: usize, end: usize) {
        self.out.token(part, start..end);
        for i in memchr_iter(b'_', &self.bytes[start..end]) {
            self.out.token(Part::Separator, start + i..start + i + 1);
        }
    }

    pub(super) fn directive(&mut self, start: usize) -> usize {
        let end = start + ascii::line_end(&self.bytes[start..]);
        let bytes = &self.bytes[..end];
        self.out.token(Part::Preprocessor, start..end);
        self.out.token(Part::Hash, start..start + 1);
        let name = start + 1 + ascii::skip_spaces(&bytes[start + 1..]);
        let mut at = name + ascii::word_len(&bytes[name..]);
        let Some(directive) = Directive::lookup(&self.text[name..at]) else {
            return end;
        };
        self.out.token(Part::Directive(directive), name..at);
        at += ascii::skip_spaces(&bytes[at..]);
        if directive == Directive::Endregion {
            return end;
        }
        if matches!(
            directive,
            Directive::Region | Directive::Error | Directive::Warning
        ) {
            self.out.token(Part::Message, at..end);
            return end;
        }
        let condition = matches!(directive, Directive::If | Directive::Elif);
        while at < end {
            let first = at;
            match bytes[at] {
                b' ' | b'\t' => at += ascii::skip_spaces(&bytes[at..]),
                b'/' if bytes[at..].starts_with(b"//") => return self.comment(at),
                b'"' => {
                    at = code::quoted_end(&self.text[..end], at);
                    self.out.token(Part::Path, first..at);
                }
                b'0'..=b'9' => {
                    at = code::number_end(bytes, at, false);
                    self.out.token(Part::Number, first..at);
                    self.out.token(Part::Decimal, first..at);
                }
                b'(' | b')' => {
                    self.out.token(Part::Bracket(bytes[at]), at..at + 1);
                    at += 1;
                }
                b'!' | b'=' | b'&' | b'|' => {
                    let (operator, size) = super::scan::operator(&bytes[at..]);
                    self.out.token(Part::Operator(operator), at..at + size);
                    at += size;
                }
                _ => {
                    at = code::ident_end(self.text, at, b"");
                    if at == first {
                        at = ascii::next_char(self.text, at);
                        continue;
                    }
                    let text = &self.text[first..at];
                    let part = match text {
                        "true" if condition => Part::Word(Word::True),
                        "false" if condition => Part::Word(Word::False),
                        _ if condition => Part::Symbol,
                        _ if matches!(directive, Directive::Define | Directive::Undef) => {
                            Part::DefineSymbol
                        }
                        _ => {
                            let Some(word) = Directive::lookup(text) else {
                                continue;
                            };
                            Part::Directive(word)
                        }
                    };
                    self.out.token(part, first..at);
                }
            }
        }
        end
    }
}
