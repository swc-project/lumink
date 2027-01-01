//! Structured values and literal bodies. Strings search for their own
//! delimiters and delegate only embedded expressions to the code scanner.

use memchr::{memchr, memchr_iter, memchr2, memchr3};

use super::{Group, Op, Part, Scanner, Sink, ascii, name_len, word};
use crate::nushell::Quote;

impl<S: Sink<Part>> Scanner<'_, S> {
    pub(super) fn value(&mut self) -> bool {
        let Some(first) = self.byte() else {
            return false;
        };
        let src = self.rest();
        match first {
            b'(' | b'[' | b'{' => {
                let group = match first {
                    b'(' => Group::Parens,
                    b'[' => Group::Table,
                    _ => Group::Block,
                };
                self.group(group);
                self.path();
            }
            b'$' if src.starts_with("$\"") || src.starts_with("$'") => self.string(true),
            b'$' => self.variable(),
            b'\'' | b'"' | b'`' => self.string(false),
            b'r' if self.raw_string() => {}
            b't' | b'f' | b'n' if matches!(word(src), "true" | "false" | "null") => {
                self.take(Part::Literal, word(src).len());
            }
            b'0' if matches!(src.as_bytes(), [_, b'x' | b'o' | b'b', b'[', ..]) => {
                self.group(Group::Binary)
            }
            b'.' if src.starts_with("...") => self.take(Part::Operator(Op::Spread), 3),
            b'.' if src.starts_with("..") && !src.starts_with("../") => {
                let end = if matches!(src.as_bytes().get(2), Some(b'=' | b'<')) {
                    3
                } else {
                    2
                };
                self.take(Part::Operator(Op::Range), end);
            }
            b'0'..=b'9' | b'-' | b'+' | b'.' => {
                let Some((digits, unit)) = numeric(src) else {
                    return false;
                };
                self.number(digits, unit);
            }
            _ => return false,
        }
        true
    }

    pub(super) fn operand(&mut self) {
        if !self.value() && self.byte() != Some(b'#') {
            self.take(Part::Bare, word(self.rest()).len());
        }
        while self.rest().starts_with("..") && self.value() {
            if !self.value() {
                break;
            }
        }
    }

    pub(super) fn record_entry(&mut self) -> bool {
        let src = self.rest();
        let (key, len) = match quoted_len(src) {
            Some(len) => (Part::QuotedKey, len),
            None => (Part::Key, name_len(src)),
        };
        if len == 0 || !src[len..].starts_with(':') {
            return false;
        }
        self.open(Part::RecordEntry);
        self.take(key, len);
        self.take(Part::Colon, 1);
        self.spaces();
        self.operand();
        self.close();
        true
    }

    pub(super) fn variable(&mut self) {
        let len = name_len(&self.rest()[1..]);
        let name = &self.rest()[1..1 + len];
        let part = match name {
            "env" => Part::Env,
            "in" => Part::Input,
            "nu" => Part::Nu,
            _ => Part::Name,
        };
        let reference = if matches!(part, Part::Name) {
            Part::Reference
        } else {
            Part::InternalVariable
        };
        self.open(Part::Variable);
        self.sink.token(reference, self.at..self.at + 1 + len);
        self.take(Part::Dollar, 1);
        self.take(part, len);
        self.path();
        self.close();
    }

    fn path(&mut self) {
        if self.byte() != Some(b'.') || self.rest().starts_with("..") {
            return;
        }
        self.open(Part::Path);
        while self.byte() == Some(b'.') && !self.rest().starts_with("..") {
            self.open(Part::Member);
            self.take(Part::Delimiter, 1);
            self.at += quoted_len(self.rest()).unwrap_or_else(|| name_len(self.rest()));
            if matches!(self.byte(), Some(b'?' | b'!')) {
                self.take(Part::Delimiter, 1);
            }
            self.close();
        }
        self.close();
    }

    fn string(&mut self, interpolated: bool) {
        let delimiter = self.rest().as_bytes()[usize::from(interpolated)];
        let escape = delimiter == b'"';
        let quote = match (interpolated, escape) {
            (false, false) => Quote::Single,
            (false, true) => Quote::Double,
            (true, false) => Quote::InterpolatedSingle,
            (true, true) => Quote::InterpolatedDouble,
        };
        self.open(Part::String(quote));
        self.take(Part::StringBegin(quote), if interpolated { 2 } else { 1 });
        loop {
            let bytes = self.rest().as_bytes();
            let stop = match (interpolated, escape) {
                (false, false) => memchr(delimiter, bytes),
                (false, true) => memchr2(delimiter, b'\\', bytes),
                (true, false) => memchr2(delimiter, b'(', bytes),
                (true, true) => memchr3(delimiter, b'(', b'\\', bytes),
            };
            let len = stop.unwrap_or(bytes.len());
            if interpolated {
                self.take(Part::Content, len);
            } else {
                self.at += len;
            }
            match self.byte() {
                Some(b'(') => self.group(Group::Interpolation),
                Some(b'\\') => {
                    let len = escape_len(&self.rest()[1..]);
                    self.take(Part::Escape, len + 1);
                }
                _ => {
                    self.eat(delimiter, Part::StringEnd(quote));
                    break;
                }
            }
        }
        self.close();
    }

    fn raw_string(&mut self) -> bool {
        let src = self.rest();
        let Some(tail) = src.strip_prefix("r#") else {
            return false;
        };
        let body = tail.trim_start_matches('#');
        let Some(content) = body.strip_prefix('\'') else {
            return false;
        };
        let hashes = &src[1..src.len() - body.len()];
        self.open(Part::String(Quote::Raw));
        self.take(Part::StringBegin(Quote::Raw), hashes.len() + 2);
        let end =
            memchr_iter(b'\'', content.as_bytes()).find(|at| content[at + 1..].starts_with(hashes));
        if let Some(at) = end {
            self.at += at;
            self.take(Part::StringEnd(Quote::Raw), hashes.len() + 1);
        } else {
            self.at = self.source.len();
        }
        self.close();
        true
    }

    pub(super) fn number(&mut self, digits: usize, unit: usize) {
        self.sink
            .token(Part::Number, self.at..self.at + digits + unit);
        self.take(Part::Digits, digits);
        if unit > 0 {
            self.take(Part::Unit, unit);
        }
    }

    pub(super) fn binary(&mut self) {
        while let Some(first) = self.byte() {
            match first {
                b'#' => self.comment(false),
                b',' | b' ' | b'\t' | b'\r' | b'\n' => self.at += 1,
                c if c.is_ascii_hexdigit() => {
                    self.number(ascii::word_len(self.rest().as_bytes()), 0)
                }
                _ => break,
            }
        }
    }
}

fn escape_len(rest: &str) -> usize {
    if let Some(hex) = rest.strip_prefix("u{") {
        let count = hex
            .bytes()
            .take(6)
            .take_while(u8::is_ascii_hexdigit)
            .count();
        if count > 0 && hex[count..].starts_with('}') {
            return count + 3;
        }
    }
    if let [b'u', digits @ ..] = rest.as_bytes()
        && digits
            .get(..4)
            .is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit))
    {
        return 5;
    }
    ascii::next_char(rest, 0)
}

// Quoted record keys, path segments and command names stay a single token.
pub(super) fn quoted_len(src: &str) -> Option<usize> {
    let quote = *src.as_bytes().first()?;
    if !matches!(quote, b'\'' | b'"' | b'`') {
        return None;
    }
    let mut at = 1;
    loop {
        let bytes = &src.as_bytes()[at..];
        if quote != b'"' {
            return Some(at + memchr(quote, bytes)? + 1);
        }
        at += memchr2(quote, b'\\', bytes)?;
        if src.as_bytes()[at] == quote {
            return Some(at + 1);
        }
        at = ascii::next_char(src, at + 1);
    }
}

fn numeric(source: &str) -> Option<(usize, usize)> {
    let bytes = source.as_bytes();
    let mut i = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let begin = i;
    if let [b'0', base @ (b'b' | b'o' | b'x'), ..] = &bytes[i..] {
        i += 2;
        let radix = match base {
            b'b' => 2,
            b'o' => 8,
            _ => 16,
        };
        while let Some(&c) = bytes.get(i) {
            if c != b'_' && !(c as char).is_digit(radix) {
                break;
            }
            i += 1;
        }
        return (i > begin + 2 && boundary(&source[i..])).then_some((i, 0));
    }
    while bytes
        .get(i)
        .is_some_and(|b| b.is_ascii_digit() || *b == b'_')
    {
        i += 1;
    }
    if i == 4 && bytes.get(i) == Some(&b'-') {
        let date = word(source);
        if datetime(date.as_bytes()) {
            return Some((date.len(), 0));
        }
    }
    if bytes.get(i) == Some(&b'.') && bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
        i += 1;
        while bytes
            .get(i)
            .is_some_and(|b| b.is_ascii_digit() || *b == b'_')
        {
            i += 1;
        }
    }
    if i == begin {
        return None;
    }
    if matches!(bytes.get(i), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(bytes.get(i + 1), Some(b'+' | b'-')));
        if bytes.get(i + 1 + sign).is_some_and(u8::is_ascii_digit) {
            i += 1 + sign;
            while bytes.get(i).is_some_and(u8::is_ascii_digit) {
                i += 1;
            }
        }
    }
    let rest = &source[i..];
    if boundary(rest) {
        return Some((i, 0));
    }
    let unit = word(rest);
    let mut buf = [0; 4];
    match ascii::lowercase(unit, &mut buf)? {
        "ns" | "us" | "µs" | "ms" | "sec" | "min" | "hr" | "day" | "wk" | "b" | "kb" | "mb"
        | "gb" | "tb" | "pb" | "eb" | "kib" | "mib" | "gib" | "tib" | "pib" | "eib" => {
            Some((i, unit.len()))
        }
        _ => None,
    }
}

// Nu dates can be bare values. Match their shape, leaving calendar and
// timezone validation to the language.
fn datetime(bytes: &[u8]) -> bool {
    let Some((date, clock)) = bytes.split_at_checked(10) else {
        return false;
    };
    if date[4] != b'-'
        || date[7] != b'-'
        || !date[..4]
            .iter()
            .chain(&date[5..7])
            .chain(&date[8..])
            .all(u8::is_ascii_digit)
    {
        return false;
    }
    if clock.is_empty() {
        return true;
    }
    matches!(
        clock,
        [
            b'T' | b't',
            b'0'..=b'9',
            b'0'..=b'9',
            b':',
            b'0'..=b'9',
            b'0'..=b'9',
            ..
        ]
    ) && clock[6..]
        .iter()
        .all(|b| matches!(b, b'0'..=b'9' | b':' | b'.' | b'+' | b'-' | b'z' | b'Z'))
}

fn boundary(rest: &str) -> bool {
    rest.is_empty()
        || rest.starts_with("..")
        || rest.as_bytes()[0].is_ascii_whitespace()
        || rest.starts_with([',', ';', '|', ')', ']', '}'])
}
