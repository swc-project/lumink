//! F# distinguishes apostrophes in identifiers, generic parameters and
//! characters. Inspect a single character before deciding which form starts.

use memchr::{memchr, memchr2, memchr3};

use super::{Quote, Role, Scanner, Sink};
use crate::{ascii::next_char, code::number_end};

const MAX_DEPTH: usize = 32;

impl<S: Sink<super::Part>> Scanner<'_, S> {
    pub(super) fn number(&mut self, start: usize) -> usize {
        let mut end = number_end(self.bytes, start, false);
        let digits = &self.bytes[start..end];
        let radix = matches!(digits, [b'0', b'x' | b'X' | b'b' | b'B' | b'o' | b'O', ..]);
        if !radix
            && self.bytes.get(end) == Some(&b'.')
            && !matches!(
                self.bytes.get(end + 1),
                Some(b'.' | b'_' | b'a'..=b'z' | b'A'..=b'Z')
            )
        {
            end += 1;
        }
        let floating = !radix && memchr3(b'.', b'e', b'E', &self.bytes[start..end]).is_some();
        let suffix = match &self.bytes[end..] {
            [b'u', b'y' | b's' | b'l' | b'L' | b'n', ..]
            | [b'U', b'L', ..]
            | [b'l' | b'L', b'f' | b'F', ..] => 2,
            [
                b'u' | b'y' | b's' | b'l' | b'L' | b'I' | b'f' | b'F' | b'm' | b'M' | b'n',
                ..,
            ] => 1,
            _ => 0,
        };
        // The query captures the entire literal. The TextMate numeric rule
        // ends before its type suffix.
        self.token(Role::Number, start, end + suffix);
        self.token(
            if floating { Role::Float } else { Role::Integer },
            start,
            end,
        );
        end + suffix
    }

    pub(super) fn apostrophe(&mut self, start: usize) -> usize {
        let at = start + 1;
        let end = match self.bytes.get(at) {
            Some(b'\\') => self.escape(at).0,
            Some(b'\n' | b'\r' | b'\'') | None => at,
            _ => next_char(self.src, at),
        };
        if end > at && self.bytes.get(end) == Some(&b'\'') {
            self.token(Role::Character, start, end + 1);
            return end + 1;
        }
        let end = self.ident(at);
        if end > at {
            self.token(Role::TypeSpan, start, end);
            self.token(Role::Type, start, end);
        }
        end
    }

    fn escape(&self, at: usize) -> (usize, Role) {
        let Some(&code) = self.bytes.get(at + 1) else {
            return (at + 1, Role::InvalidEscape);
        };
        let (first, digits) = match code {
            b'\r' | b'\n' => return (at + 1, Role::Continuation),
            b'\\' | b'\'' | b'"' | b'a' | b'b' | b'f' | b'n' | b'r' | b't' | b'v' => {
                return (at + 2, Role::Escape);
            }
            b'x' => (at + 2, 2),
            b'u' => (at + 2, 4),
            b'U' => (at + 2, 8),
            b'0'..=b'9' => (at + 1, 3),
            _ => return (next_char(self.src, at + 1), Role::InvalidEscape),
        };
        let len = self.bytes[first..]
            .iter()
            .take(digits)
            .take_while(|c| {
                if digits == 3 {
                    c.is_ascii_digit()
                } else {
                    c.is_ascii_hexdigit()
                }
            })
            .count();
        let valid = len == digits && (digits != 3 || &self.bytes[first..first + len] <= b"255");
        (
            first + len,
            if valid {
                Role::Escape
            } else {
                Role::InvalidEscape
            },
        )
    }

    pub(super) fn string(&mut self, start: usize, quote_at: usize) -> usize {
        let prefix = &self.bytes[start..quote_at];
        let verbatim = prefix.contains(&b'@');
        let interpolated =
            prefix.contains(&b'$') && !prefix.starts_with(b"$$") && self.depth < MAX_DEPTH;
        let (kind, width) = if verbatim {
            (Quote::Verbatim, 1)
        } else if self.bytes[quote_at..].starts_with(b"\"\"\"") {
            (Quote::Triple, 3)
        } else {
            (Quote::Double, 1)
        };
        let mut at = quote_at + width;
        // The Zed string includes '$' and a possible byte-array suffix.
        let body = quote_at - usize::from(verbatim);
        self.open(Role::String, start);
        self.open(Role::Body(kind), body);
        self.token(Role::QuoteOpen, body, at);
        while at < self.bytes.len() {
            let rest = &self.bytes[at..];
            if !interpolated {
                let special = match kind {
                    Quote::Verbatim => memchr(b'"', rest),
                    Quote::Double => memchr3(b'"', b'\\', b'%', rest),
                    Quote::Triple => memchr2(b'"', b'%', rest),
                };
                let Some(delta) = special else {
                    at = self.bytes.len();
                    break;
                };
                at += delta;
            }
            match self.bytes[at] {
                b'"' if kind == Quote::Verbatim && self.bytes.get(at + 1) == Some(&b'"') => {
                    self.token(Role::Escape, at, at + 2);
                    at += 2;
                }
                b'"' if width == 1 || self.bytes[at..].starts_with(b"\"\"\"") => {
                    self.token(Role::QuoteClose, at, at + width);
                    at += width;
                    break;
                }
                b'\\' if kind == Quote::Double => {
                    let (end, role) = self.escape(at);
                    self.token(role, at, end);
                    at = end;
                }
                b'%' if kind != Quote::Verbatim => {
                    let end = format_end(self.bytes, at);
                    let hole = interpolated && end > at + 1 && self.bytes.get(end) == Some(&b'{');
                    if hole {
                        self.token(Role::Format, at, end + 1);
                    }
                    if end > at + 1 {
                        self.token(Role::Printf, at, end);
                    }
                    at = if hole { self.hole(end, true) } else { end };
                }
                b'{' if interpolated => {
                    if self.bytes.get(at + 1) == Some(&b'{') {
                        at += 2;
                    } else {
                        at = self.hole(at, false);
                    }
                }
                _ => at += 1,
            }
        }
        self.out.close(at);
        if self.bytes.get(at) == Some(&b'B') {
            at += 1;
        }
        self.out.close(at);
        at
    }

    fn hole(&mut self, start: usize, formatted: bool) -> usize {
        self.depth += 1;
        if !formatted {
            self.token(Role::Bracket, start, start + 1);
            self.token(Role::Special, start, start + 1);
        }
        let mut end = self.code(start + 1);
        if self.bytes.get(end) == Some(&b'}') {
            self.token(Role::Bracket, end, end + 1);
            self.token(Role::Special, end, end + 1);
            end += 1;
        }
        self.depth -= 1;
        end
    }

    pub(super) fn block_comment(&mut self, start: usize) -> usize {
        let mut at = start;
        let mut depth = 0;
        while let Some(delta) = memchr2(b'(', b'*', &self.bytes[at..]) {
            at += delta;
            let next = &self.bytes[at..];
            if next.starts_with(b"(*)") {
                // (*) names the multiplication operator, even inside comments.
                at += 3;
            } else if next.starts_with(b"(*") {
                if depth < MAX_DEPTH {
                    let role = if depth == 0 {
                        Role::BlockComment(next.starts_with(b"(**") && !next.starts_with(b"(**)"))
                    } else {
                        Role::NestedComment
                    };
                    self.open(role, at);
                    self.token(Role::CommentMark, at, at + 2);
                }
                depth += 1;
                at += 2;
            } else if next.starts_with(b"*)") {
                depth -= 1;
                if depth < MAX_DEPTH {
                    self.token(Role::CommentMark, at, at + 2);
                    self.out.close(at + 2);
                }
                at += 2;
                if depth == 0 {
                    return at;
                }
            } else {
                at += 1;
            }
        }
        for _ in 0..depth.min(MAX_DEPTH) {
            self.out.close(self.bytes.len());
        }
        self.bytes.len()
    }
}

/// End of a printf conversion, or just past '%' when it is ordinary text.
fn format_end(bytes: &[u8], start: usize) -> usize {
    let mut at = start + 1;
    while matches!(bytes.get(at), Some(b'0'..=b'9' | b'-' | b'.' | b'+')) {
        at += 1;
    }
    if bytes
        .get(at)
        .is_some_and(|c| b"atfFeEgGMbcsdixXouOA".contains(c))
    {
        at + 1
    } else {
        start + 1
    }
}
