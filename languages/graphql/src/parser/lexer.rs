//! Scan raw spellings. Names become keywords only in the relevant production.

use lumink_core::ByteRange;

use super::{ErrorKind, Event, EventKind, EventSink, Owner, SyntaxKind as K, recovery};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LexError {
    Number,
    String,
    LineBreakInString,
}

impl From<LexError> for ErrorKind {
    fn from(error: LexError) -> Self {
        match error {
            LexError::Number => Self::InvalidNumber,
            LexError::String | LexError::LineBreakInString => Self::InvalidString,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Token {
    pub kind: K,
    pub range: ByteRange,
    pub error: Option<LexError>,
    leading: u32,
}

impl Token {
    pub(super) fn is_unknown_char(self) -> bool {
        self.kind == K::Error && self.error.is_none()
    }

    /// Delay comments and commas until the grammar has closed any preceding
    /// regions. Only a gap containing non-whitespace trivia needs a second pass.
    pub(super) fn trivia(&mut self, bytes: &[u8], context: K, sink: &mut impl EventSink) {
        if self.leading != self.range.start {
            self.emit_trivia(bytes, context, sink);
            self.leading = self.range.start;
        }
    }

    fn emit_trivia(&self, bytes: &[u8], context: K, sink: &mut impl EventSink) {
        let mut start = self.leading as usize;
        while start < self.range.start as usize {
            let (kind, end) = if bytes[start] == b'#' {
                (K::Comment, comment_end(bytes, start + 1))
            } else {
                (K::Comma, start + 1)
            };
            sink.emit(Event {
                kind: EventKind::Token {
                    kind,
                    owner: Owner::new(context),
                },
                range: ByteRange {
                    start: start as u32,
                    end: end as u32,
                },
            });
            start = whitespace(bytes, end);
        }
    }
}

fn whitespace(bytes: &[u8], mut pos: usize) -> usize {
    loop {
        match bytes.get(pos) {
            Some(b' ' | b'\r' | b'\n' | b'\t') => pos += 1,
            Some(0xef) if bytes[pos..].starts_with(b"\xef\xbb\xbf") => pos += 3,
            _ => return pos,
        }
    }
}

fn comment_end(bytes: &[u8], mut pos: usize) -> usize {
    while let Some(byte) = bytes.get(pos) {
        if matches!(byte, b'\n' | b'\r') {
            break;
        }
        pos += 1;
    }
    pos
}

/// Look through comments and commas without staging a list of trivia.
pub(super) fn significant(bytes: &[u8], mut pos: usize) -> usize {
    loop {
        pos = whitespace(bytes, pos);
        match bytes.get(pos) {
            Some(b',') => pos += 1,
            Some(b'#') => pos = comment_end(bytes, pos + 1),
            _ => return pos,
        }
    }
}

// The lexer and delimiter lookahead both skip runs of GraphQL NameContinue.
const NAME_CONTINUE: [bool; 256] = {
    let mut table = [false; 256];
    let mut i = 0;
    while i < table.len() {
        let byte = i as u8;
        table[i] = byte.is_ascii_alphanumeric() || byte == b'_';
        i += 1;
    }
    table
};

pub(super) fn name_end(bytes: &[u8], mut pos: usize) -> usize {
    while let Some(&b) = bytes.get(pos)
        && NAME_CONTINUE[usize::from(b)]
    {
        pos += 1;
    }
    pos
}

pub(super) fn scan(source: &str, pos: usize) -> Token {
    let bytes = source.as_bytes();
    let leading = whitespace(bytes, pos);
    // Most gaps end at the first non-whitespace byte. Only comments and
    // commas need another pass when the parser emits the trivia.
    let start = match bytes.get(leading) {
        Some(b',' | b'#') => significant(bytes, leading),
        _ => leading,
    };
    let mut end = start;
    let mut error = None;
    let kind = match bytes.get(start) {
        None => K::Eof,
        Some(b'a'..=b'z' | b'A'..=b'Z' | b'_') => {
            end = name_end(bytes, start + 1);
            K::Ident
        }
        Some(b'"') => {
            (end, error) = string(bytes, start);
            K::String
        }
        Some(b'0'..=b'9' | b'-') => {
            let (next, kind, valid) = number(bytes, start);
            end = next;
            if !valid {
                error = Some(LexError::Number);
            }
            kind
        }
        Some(b'.') if bytes[start..].starts_with(b"...") => {
            end += 3;
            K::Spread
        }
        Some(&byte) if byte.is_ascii() => {
            end += 1;
            K::punctuation(byte).unwrap_or(K::Error)
        }
        Some(_) => {
            end += 1;
            while !source.is_char_boundary(end) {
                end += 1;
            }
            K::Error
        }
    };
    Token {
        kind: if error.is_some() { K::Error } else { kind },
        leading: leading as u32,
        range: ByteRange {
            start: start as u32,
            end: end as u32,
        },
        error,
    }
}

fn number(bytes: &[u8], start: usize) -> (usize, K, bool) {
    let mut pos = start + usize::from(bytes[start] == b'-');
    let integer = pos;
    while bytes.get(pos).is_some_and(u8::is_ascii_digit) {
        pos += 1;
    }
    let mut valid = pos > integer && (pos == integer + 1 || bytes[integer] != b'0');
    let mut kind = K::Int;
    if bytes.get(pos) == Some(&b'.') {
        kind = K::Float;
        pos += 1;
        let fraction = pos;
        while bytes.get(pos).is_some_and(u8::is_ascii_digit) {
            pos += 1;
        }
        valid &= pos > fraction;
    }
    if matches!(bytes.get(pos), Some(b'e' | b'E')) {
        kind = K::Float;
        pos += 1;
        if matches!(bytes.get(pos), Some(b'+' | b'-')) {
            pos += 1;
        }
        let exponent = pos;
        while bytes.get(pos).is_some_and(u8::is_ascii_digit) {
            pos += 1;
        }
        valid &= pos > exponent;
    }
    valid &= !matches!(
        bytes.get(pos),
        Some(b'.' | b'a'..=b'z' | b'A'..=b'Z' | b'_')
    );
    (pos, kind, valid)
}

fn string(bytes: &[u8], start: usize) -> (usize, Option<LexError>) {
    if bytes[start..].starts_with(b"\"\"\"") {
        let mut pos = start + 3;
        while pos < bytes.len() {
            match bytes[pos] {
                b'\\' if bytes[pos + 1..].starts_with(b"\"\"\"") => pos += 4,
                b'"' if bytes[pos..].starts_with(b"\"\"\"") => return (pos + 3, None),
                _ => pos += 1,
            }
        }
        return (
            unfinished_block_end(bytes, start + 3),
            Some(LexError::String),
        );
    }

    let mut pos = start + 1;
    let mut valid = true;
    while let Some(byte) = bytes.get(pos) {
        match byte {
            b'"' => return (pos + 1, (!valid).then_some(LexError::String)),
            b'\n' | b'\r' => return (pos, Some(LexError::LineBreakInString)),
            b'\\' => {
                pos += 1;
                match bytes.get(pos) {
                    Some(b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => pos += 1,
                    Some(b'u') => {
                        pos += 1;
                        if let Some(end) = unicode_escape(bytes, pos) {
                            pos = end;
                        } else {
                            valid = false;
                        }
                    }
                    _ => valid = false,
                }
            }
            _ => pos += 1,
        }
    }
    (pos, Some(LexError::String))
}

// Only an exhaustive search for the closing delimiter can disambiguate
// literal GraphQL examples in a description from a real following definition.
#[cold]
fn unfinished_block_end(bytes: &[u8], mut from: usize) -> usize {
    while let Some(n) = bytes[from..]
        .iter()
        .position(|b| matches!(b, b'\r' | b'\n'))
    {
        let end = from + n;
        from = significant(bytes, end);
        if recovery::definition_header(bytes, from, name_end(bytes, from)) {
            return end;
        }
    }
    bytes.len()
}

// Check the scalar without allocating or replacing the original spelling.
fn unicode_escape(bytes: &[u8], pos: usize) -> Option<usize> {
    fn hex(bytes: &[u8]) -> Option<u32> {
        bytes.iter().try_fold(0, |value, &byte| {
            Some(value * 16 + char::from(byte).to_digit(16)?)
        })
    }

    if bytes.get(pos) == Some(&b'{') {
        let digits = &bytes[pos + 1..];
        let len = digits.iter().take(7).position(|&byte| byte == b'}')?;
        if len == 0 {
            return None;
        }
        char::from_u32(hex(&digits[..len])?)?;
        return Some(pos + len + 2);
    }
    let value = hex(bytes.get(pos..pos + 4)?)?;
    if (0xd800..=0xdbff).contains(&value) && bytes[pos + 4..].starts_with(b"\\u") {
        let tail = hex(bytes.get(pos + 6..pos + 10)?)?;
        return (0xdc00..=0xdfff).contains(&tail).then_some(pos + 10);
    }
    char::from_u32(value)?;
    Some(pos + 4)
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Delimiter {
    Open(u32),
    Close(u32, u8),
}

// Only comments and strings can hide a delimiter. Use their normal
// scanners even for malformed input. All delimiter bytes are ASCII.
pub(super) fn delimiters(bytes: &[u8], start: u32) -> impl Iterator<Item = Delimiter> {
    let mut pos = start as usize;
    std::iter::from_fn(move || {
        while let Some(&byte) = bytes.get(pos) {
            let at = pos;
            pos += 1;
            if NAME_CONTINUE[usize::from(byte)] {
                pos = name_end(bytes, pos);
                continue;
            }
            match byte {
                b'#' => pos = comment_end(bytes, pos),
                b'"' => pos = string(bytes, at).0,
                b'{' | b'[' | b'(' => return Some(Delimiter::Open(at as u32)),
                b'}' => return Some(Delimiter::Close(pos as u32, b'{')),
                b']' => return Some(Delimiter::Close(pos as u32, b'[')),
                b')' => return Some(Delimiter::Close(pos as u32, b'(')),
                _ => {}
            }
        }
        None
    })
}

#[cfg(test)]
mod tests {
    use super::{Delimiter, K, delimiters, scan};

    #[test]
    fn delimiter_lookahead_matches_token_boundaries_during_edits() {
        let source = concat!(
            "query T { f_2(x: [0.1e-2, {k: \"😀\\\"})]\"}]) # ([{\r\n",
            "g(s: \"\"\"text ] \\\"\"\" {\nquery X { h }\n\"\"\") }\n",
            "type T { é: [ID!]! }\n",
        );
        for (offset, ch) in source.char_indices() {
            let prefix = &source[..offset + ch.len_utf8()];
            let mut actual = delimiters(prefix.as_bytes(), 0);
            let mut pos = 0;
            loop {
                let token = scan(prefix, pos);
                pos = token.range.end as usize;
                let expected = match token.kind {
                    K::Eof => break,
                    K::LBrace | K::LBracket | K::LParen => Delimiter::Open(token.range.start),
                    K::RBrace => Delimiter::Close(token.range.end, b'{'),
                    K::RBracket => Delimiter::Close(token.range.end, b'['),
                    K::RParen => Delimiter::Close(token.range.end, b'('),
                    _ => continue,
                };
                assert_eq!(actual.next(), Some(expected), "{prefix:?}");
            }
            assert_eq!(actual.next(), None, "{prefix:?}");
        }
    }
}
