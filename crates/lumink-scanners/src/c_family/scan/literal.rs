use super::*;
use memchr::{memchr_iter, memchr3};

impl<'s, S: Sink<Part<'s>>> Scanner<'s, '_, S> {
    pub(super) fn comment(&mut self, line: bool) {
        let start = self.at;
        let second = if line { b'/' } else { b'*' };
        let mark = self.byte(start + 2);
        let doc = (mark == b'!' || mark == second) && self.byte(start + 3) != b'/';
        let kind = match (line, doc) {
            (true, true) => Comment::DocLine,
            (true, false) => Comment::Line,
            (false, true) => Comment::DocBlock,
            (false, false) => Comment::Block,
        };
        let end = if line {
            let mut at = start + 2;
            loop {
                at += ascii::line_end(&self.b[at..]);
                if at == self.b.len() || self.b[at - 1] != b'\\' {
                    break at;
                }
                at = self.line_break(at);
            }
        } else {
            let end = code::block_comment_end(self.b, start, false);
            self.first |= memchr::memchr2(b'\r', b'\n', &self.b[start..end]).is_some();
            end
        };
        self.take(Role::Comment(kind), end);
        let closed = !line && end >= start + 4 && self.b[end - 2..end] == *b"*/";
        let mark = if closed { end - 2 } else { end };
        self.token(
            Role::CommentStart(kind),
            start,
            (start + 2 + usize::from(doc)).min(mark),
        );
        self.token(Role::CommentEnd(kind), mark, end);
    }

    pub(super) fn prefixed_string(&mut self) -> bool {
        let mut at = self.at;
        if self.b[at..].starts_with(b"u8") {
            at += 2;
        } else if matches!(self.b[at], b'u' | b'U' | b'L') {
            at += 1;
        }
        if self.lang.cpp() && self.b[at..].starts_with(b"R\"") {
            return self.raw_string(at + 1);
        }
        if matches!(self.byte(at), b'\'' | b'"') {
            self.quoted(at);
            return true;
        }
        false
    }

    fn raw_string(&mut self, quote: usize) -> bool {
        // C++ restricts the delimiter to at most sixteen basic characters.
        // Checking every ')' against it therefore costs bounded work.
        let d = quote + 1;
        let mut open = d;
        while open - d <= 16 {
            match self.byte(open) {
                b'(' => break,
                b')' | b'\\' => return false,
                b'!'..=b'~' => open += 1,
                _ => return false,
            }
        }
        if open - d > 16 {
            return false;
        }
        let delimiter = &self.b[d..open];
        let begin = open + 1;
        let close = memchr_iter(b')', &self.b[begin..])
            .map(|i| begin + i)
            .find(|&i| {
                self.b[i + 1..].starts_with(delimiter) && self.byte(i + 1 + delimiter.len()) == b'"'
            });
        let start = self.at;
        self.open(Role::String(Quote::Raw));
        self.take(Role::StringStart, begin);
        self.token(Role::Encoding, start, quote);
        if !S::SCOPES {
            self.token(Role::RawDelimiter, d, open);
            self.token(Role::RawBracket, open, begin);
        }
        if let Some(i) = close {
            self.at = i;
            self.take(Role::StringEnd, i + 2 + delimiter.len());
            if !S::SCOPES {
                self.token(Role::RawBracket, i, i + 1);
                self.token(Role::RawDelimiter, i + 1, i + 1 + delimiter.len());
            }
        } else {
            self.at = self.b.len();
        }
        self.close();
        self.literal_end();
        true
    }

    pub(super) fn quoted(&mut self, quote: usize) {
        let start = self.at;
        let mark = self.b[quote];
        let single = mark == b'\'';
        self.open(Role::String(if single {
            Quote::Single
        } else {
            Quote::Double
        }));
        self.take(Role::StringStart, quote + 1);
        if self.b[start] == b'@' {
            self.token(Role::ObjMark, start, quote);
        } else {
            self.token(Role::Encoding, start, quote);
        }
        while self.at < self.b.len() {
            let at = self.at;
            match self.b[at] {
                b if b == mark => {
                    self.take(Role::StringEnd, at + 1);
                    break;
                }
                b'\r' | b'\n' => break,
                b'\\' => {
                    let mut end = at + 2;
                    match self.byte(at + 1) {
                        b'u' | b'U' => {
                            let width = if self.b[at + 1] == b'u' { 4 } else { 8 };
                            end += self.b[end..]
                                .iter()
                                .take(width)
                                .take_while(|b| b.is_ascii_hexdigit())
                                .count();
                        }
                        b'x' => {
                            while self.byte(end).is_ascii_hexdigit() {
                                end += 1;
                            }
                        }
                        b'0'..=b'7' => {
                            while end - at < 4 && matches!(self.byte(end), b'0'..=b'7') {
                                end += 1;
                            }
                        }
                        b'\r' | b'\n' => end = self.line_break(at + 1),
                        _ => end = ascii::next_char(self.source, at + 1),
                    }
                    self.take(Role::Escape(single), end);
                }
                b'%' if !single => {
                    let end = placeholder(self.b, at);
                    if end > at + 1 {
                        self.take(Role::Placeholder, end);
                    } else {
                        self.at += 1;
                    }
                }
                _ => self.at += 1,
            }
        }
        self.close();
        self.literal_end();
    }

    fn literal_end(&mut self) {
        self.ctx.prev = Prev::Value;
        if self.lang.cpp() && self.name_start(self.at) {
            self.take(Role::LiteralSuffix, self.word_end(self.at));
        }
    }

    pub(super) fn header(&mut self) {
        let lt = self.b[self.at] == b'<';
        let close = if lt { b'>' } else { b'"' };
        self.open(Role::String(Quote::Include(lt)));
        self.take(Role::StringStart, self.at + 1);
        let line = &self.b[self.at..];
        self.at += memchr3(close, b'\n', b'\r', line).unwrap_or(line.len());
        if self.byte(self.at) == close {
            self.take(Role::StringEnd, self.at + 1);
        }
        self.close();
    }

    pub(super) fn number(&mut self) {
        let start = self.at;
        let (radix, skip) = match self.b[start..] {
            [b'0', b'x' | b'X', ..]
                if self.byte(start + 2).is_ascii_hexdigit()
                    || self.byte(start + 2) == b'.' && self.byte(start + 3).is_ascii_hexdigit() =>
            {
                (Radix::Hex, 2)
            }
            [b'0', b'b' | b'B', b'0' | b'1', ..] => (Radix::Binary, 2),
            _ => (Radix::Decimal, 0),
        };
        let first = start + skip;
        let whole = digits(self.b, first, radix);
        let hex = radix == Radix::Hex;
        let dot = self.byte(whole) == b'.' && radix != Radix::Binary;
        let mut tail = if dot {
            digits(self.b, whole + 1, radix)
        } else {
            whole
        };
        let mut exponent = None;
        if radix != Radix::Binary
            && self
                .byte(tail)
                .eq_ignore_ascii_case(&if hex { b'p' } else { b'e' })
        {
            let digits_start = tail + 1 + usize::from(matches!(self.byte(tail + 1), b'+' | b'-'));
            if self.byte(digits_start).is_ascii_digit() {
                exponent = Some((tail, digits_start));
                tail = digits(self.b, digits_start, Radix::Decimal);
            }
        }
        let float = dot || exponent.is_some();
        let radix =
            if !float && radix == Radix::Decimal && self.b[start] == b'0' && whole - start > 1 {
                Radix::Octal
            } else {
                radix
            };
        let mut end = tail;
        if float {
            if matches!(self.byte(end), b'f' | b'F' | b'l' | b'L' | b'h' | b'H') {
                end += 1;
            }
        } else {
            while end - tail < 3
                && matches!(self.byte(end), b'u' | b'U' | b'l' | b'L' | b'z' | b'Z')
            {
                end += 1;
            }
        }
        if self.lang.cpp() && self.name_start(end) {
            end = tail;
        }
        self.take(Role::Number, end);
        let first = first + usize::from(radix == Radix::Octal);
        self.token(Role::Prefix(radix), start, first);
        self.token(Role::Digits(radix), first, whole);
        if dot {
            self.token(
                if hex {
                    Role::Digits(radix)
                } else {
                    Role::Point
                },
                whole,
                whole + 1,
            );
            self.token(
                Role::Digits(radix),
                whole + 1,
                exponent.map_or(tail, |e| e.0),
            );
        }
        if let Some((mark, d)) = exponent {
            self.token(Role::Exponent(hex), mark, mark + 1);
            self.token(
                Role::ExponentSign(hex, self.b[mark + 1] == b'-'),
                mark + 1,
                d,
            );
            self.token(Role::ExponentDigits(hex), d, tail);
        }
        self.token(Role::Suffix(float), tail, end);
        self.literal_end();
    }
}

// Apostrophes are separators in C++14 and C23 only between radix digits.
fn digits(bytes: &[u8], mut at: usize, radix: Radix) -> usize {
    let start = at;
    let valid = |b: &u8| match radix {
        Radix::Binary => matches!(b, b'0' | b'1'),
        Radix::Hex => b.is_ascii_hexdigit(),
        _ => b.is_ascii_digit(),
    };
    while let Some(b) = bytes.get(at) {
        if valid(b) {
            at += 1;
        } else if *b == b'\'' && at > start && bytes.get(at + 1).is_some_and(valid) {
            at += 2;
        } else {
            break;
        }
    }
    at
}

fn placeholder(bytes: &[u8], start: usize) -> usize {
    let mut at = start + 1;
    while let Some(
        b'-'
        | b'+'
        | b' '
        | b'#'
        | b'0'..=b'9'
        | b'.'
        | b'*'
        | b'$'
        | b'h'
        | b'l'
        | b'j'
        | b'z'
        | b't'
        | b'L',
    ) = bytes.get(at)
    {
        at += 1;
    }
    if matches!(
        bytes.get(at),
        Some(
            b'd' | b'i'
                | b'u'
                | b'o'
                | b'x'
                | b'X'
                | b'f'
                | b'F'
                | b'e'
                | b'E'
                | b'g'
                | b'G'
                | b'a'
                | b'A'
                | b'c'
                | b's'
                | b'p'
                | b'n'
                | b'@'
                | b'%'
        )
    ) {
        at + 1
    } else {
        start + 1
    }
}
