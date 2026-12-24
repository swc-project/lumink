//! TextMate recognizes slash-delimited patterns by spelling, independent of the callee.

use super::{Collector, scopes};
use crate::strings::{Quote, escape};
use lumink_core::ByteRange;

impl Collector<'_> {
    pub(super) fn regexp(&mut self, span: ByteRange) -> bool {
        let text = &self.source[span.start as usize..span.end as usize];
        let Some(end) = delimiter(text) else {
            return false;
        };
        let single = text.starts_with('\'');
        self.layer(
            span,
            if single {
                scopes!("string.regexp.single-quoted.php")
            } else {
                scopes!("string.regexp.double-quoted.php")
            },
        );
        self.layer(
            (span.start..span.start + 2).into(),
            scopes!("punctuation.definition.string.begin.php"),
        );
        let bytes = text.as_bytes();
        let mut pos = 2;
        while pos < end {
            let start = span.start + pos as u32;
            let tail = &bytes[pos..end];
            match tail[0] {
                b'[' => {
                    let open = if tail.starts_with(b"[^]") {
                        3
                    } else if tail.starts_with(b"[]") {
                        2
                    } else {
                        1
                    };
                    let close = tail[open..]
                        .iter()
                        .position(|&b| b == b']')
                        .map(|i| i + open);
                    let len = close.map_or(tail.len(), |i| i + 1);
                    let stop = start + len as u32;
                    self.layer(
                        (start..stop).into(),
                        scopes!("string.regexp.character-class.php"),
                    );
                    self.layer(
                        (start..start + open as u32).into(),
                        scopes!("punctuation.definition.character-class.php"),
                    );
                    if !single {
                        self.escapes(
                            (start + open as u32..stop - u32::from(close.is_some())).into(),
                            Quote::Double,
                        );
                    }
                    if close.is_some() {
                        self.layer(
                            (stop - 1..stop).into(),
                            scopes!("punctuation.definition.character-class.php"),
                        );
                    }
                    pos += len;
                }
                b'{' if let Some(len) = repetition(tail) => {
                    let stop = start + len as u32;
                    self.layer(
                        (start..stop).into(),
                        scopes!("string.regexp.arbitrary-repetition.php"),
                    );
                    self.layer(
                        (start..start + 1).into(),
                        scopes!("punctuation.definition.arbitrary-repetition.php"),
                    );
                    self.layer(
                        (stop - 1..stop).into(),
                        scopes!("punctuation.definition.arbitrary-repetition.php"),
                    );
                    pos += len;
                }
                b'\\' => {
                    let (len, scope) = if single {
                        (
                            single_escape(&text[pos..end]),
                            scopes!("constant.character.escape.php"),
                        )
                    } else if let Some(len) = regex_escape(tail) {
                        (len, scopes!("constant.character.escape.regex.php"))
                    } else if let Some((len, kind)) = escape(tail, Quote::Double) {
                        (len, super::strings::escape_scope(kind))
                    } else {
                        pos += 1;
                        continue;
                    };
                    self.layer((start..start + len as u32).into(), scope);
                    pos += len;
                }
                b'$' | b'^' | b'+' | b'*' => {
                    self.layer(
                        (start..start + 1).into(),
                        scopes!("keyword.operator.regexp.php"),
                    );
                    pos += 1;
                }
                _ => pos += 1,
            }
        }
        self.layer(
            (span.start + end as u32..span.end).into(),
            scopes!("punctuation.definition.string.end.php"),
        );
        true
    }
}

fn regex_escape(text: &[u8]) -> Option<usize> {
    let slashes = if text.get(1) == Some(&b'\\') { 2 } else { 1 };
    b".$^[]{}"
        .contains(text.get(slashes)?)
        .then_some(slashes + 1)
}

fn single_escape(text: &str) -> usize {
    let bytes = text.as_bytes();
    let prefix = if bytes.starts_with(b"\\\\") && bytes.get(2) != Some(&b'\'') {
        2
    } else {
        1
    };
    let len = prefix + text[prefix..].chars().next().map_or(0, char::len_utf8);
    if prefix == 2 && bytes.get(2) == Some(&b'\\') && matches!(bytes.get(3), Some(b'\\' | b'\'')) {
        4
    } else {
        len
    }
}

fn delimiter(raw: &str) -> Option<usize> {
    let text = raw.as_bytes();
    if !matches!(text, [b'\'' | b'"', b'/', _, _, _, ..]) || text.first() != text.last() {
        return None;
    }
    let mut pos = 2;
    while pos < text.len() - 1 {
        match text[pos] {
            b'\r' | b'\n' => return None,
            b'\\' if text[0] == b'\'' => pos += single_escape(&raw[pos..text.len() - 1]),
            b'\\' => pos += 2,
            b'/' => {
                return (pos > 2
                    && text[pos + 1..text.len() - 1]
                        .iter()
                        .all(|b| b"imsxeADSUXu".contains(b)))
                .then_some(pos);
            }
            _ => pos += 1,
        }
    }
    None
}

fn repetition(tail: &[u8]) -> Option<usize> {
    let digits = |bytes: &[u8]| bytes.iter().take_while(|b| b.is_ascii_digit()).count();
    let first = digits(&tail[1..]);
    if first == 0 {
        return None;
    }
    let mut pos = 1 + first;
    if tail.get(pos) == Some(&b',') {
        let count = digits(&tail[pos + 1..]);
        if count == 0 {
            return None;
        }
        pos += 1 + count;
    }
    (tail.get(pos) == Some(&b'}')).then_some(pos + 1)
}
