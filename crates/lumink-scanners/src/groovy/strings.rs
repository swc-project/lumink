use super::{Part, Quote, Region, Role as R, Scanner, Sink, scan::is_constant};
use crate::code;
use memchr::{memchr_iter, memchr2, memchr3};

impl<S: Sink<Part>> Scanner<'_, S> {
    pub(super) fn quoted(&mut self, quote: u8) {
        let triple = self.bytes[self.at..].starts_with(&[quote; 3]);
        let double = quote == b'"';
        let kind = match (double, triple) {
            (false, false) => Quote::Single,
            (false, true) => Quote::TripleSingle,
            (true, false) => Quote::Double,
            (true, true) => Quote::TripleDouble,
        };
        let width = if triple { 3 } else { 1 };
        self.open(R::String(kind));
        self.take(R::StringOpen, self.at + width);
        while let Some(byte) = self.byte() {
            match byte {
                b'\\' => self.take(R::Escape, code::escaped_end(self.source, self.at)),
                b'$' if double => self.interpolation(),
                b'\r' | b'\n' if !triple => break,
                c if c == quote => {
                    if !triple || self.bytes[self.at..].starts_with(&[quote; 3]) {
                        self.take(R::StringClose, self.at + width);
                        break;
                    }
                    self.at += 1;
                }
                _ if triple => {
                    let rest = &self.bytes[self.at..];
                    let next = if double {
                        memchr3(quote, b'\\', b'$', rest)
                    } else {
                        memchr2(quote, b'\\', rest)
                    };
                    self.at += next.unwrap_or(rest.len());
                }
                // All sentinels are ASCII, so these byte advances cannot
                // leave a token boundary in the middle of a character.
                _ => self.at += 1,
            }
        }
        self.close();
    }

    /// A slashy string only escapes slashes. Dollar-slashy strings change
    /// both the delimiter and escape character, including escaped closers.
    pub(super) fn slashy(&mut self, dollar: bool) {
        self.open(R::String(if dollar {
            Quote::DollarSlashy
        } else {
            Quote::Slashy
        }));
        self.slash_delimiter(dollar, true);
        while self.at < self.bytes.len() {
            let rest = &self.bytes[self.at..];
            let offset = if dollar {
                memchr2(b'/', b'$', rest)
            } else {
                memchr3(b'/', b'$', b'\\', rest)
            };
            let Some(offset) = offset else {
                self.at = self.bytes.len();
                break;
            };
            self.at += offset;
            let rest = &rest[offset..];
            match rest {
                [b'/', ..] if !dollar || rest.get(1) == Some(&b'$') => {
                    self.slash_delimiter(dollar, false);
                    break;
                }
                [b'$', b'$' | b'/', ..] if dollar => self.take(R::Escape, self.at + 2),
                [b'$', ..] => self.interpolation(),
                [b'\\', b'/', ..] => self.take(R::Escape, self.at + 2),
                [b'\\', ..] => self.take(R::RegexEscape, code::escaped_end(self.source, self.at)),
                _ => self.at += 1,
            }
        }
        self.close();
    }

    fn slash_delimiter(&mut self, dollar: bool, open: bool) {
        if dollar {
            self.take(
                if open {
                    R::DollarSlashOpen
                } else {
                    R::DollarSlashClose
                },
                self.at + 2,
            );
        } else {
            self.token(R::Operator, self.at, self.at + 1);
            self.take(if open { R::SlashOpen } else { R::SlashClose }, self.at + 1);
        }
    }

    fn interpolation(&mut self) {
        let start = self.at;
        if self.bytes.get(start + 1) == Some(&b'{') {
            self.open(R::Interpolation);
            self.token(R::EmbeddedDelimiter, start, start + 2);
            self.take(R::Dollar, start + 1);
            self.take(R::Bracket, start + 2);
            let previous = self.embedded;
            self.embedded = true;
            self.region(Region::Interpolation);
            self.embedded = previous;
            if self.byte() == Some(b'}') {
                self.token(R::EmbeddedDelimiter, self.at, self.at + 1);
                self.take(R::Bracket, self.at + 1);
            }
            self.close();
            return;
        }
        if !self.ident_start(start + 1) || self.bytes[start + 1] == b'$' {
            self.at += 1;
            return;
        }
        // Keep each reference whole. TextMate's repeated character match
        // otherwise splits every character after the first into a new run.
        self.open(R::ShortReference);
        self.take(R::Dollar, start + 1);
        let name = self.at;
        let mut end = code::ident_end(self.source, name, b"");
        while self.bytes.get(end) == Some(&b'.')
            && self.ident_start(end + 1)
            && self.bytes[end + 1] != b'$'
        {
            end = code::ident_end(self.source, end + 1, b"");
        }
        self.take(R::Identifier, end);
        if is_constant(&self.source[name..end]) {
            self.token(R::ReferenceConstant, name, end);
        }
        for dot in memchr_iter(b'.', &self.bytes[name..end]) {
            self.token(R::Dereference, name + dot, name + dot + 1);
        }
        self.close();
    }
}
