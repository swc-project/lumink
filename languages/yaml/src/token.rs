//! Editor classifications shared by both syntax vocabularies.
use crate::parser::{Event, EventKind, ScalarStyle, span_text};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
    Key,
    String,
    BlockString,
    Number,
    Boolean,
    Null,
    Comment,
    Anchor,
    Alias,
    Tag,
    Punctuation,
    Directive,
    DocumentMarker,
    BlockHeader,
}

impl Kind {
    // Only string keys get both string and property captures in Zed.
    // TextMate receives the key role independently on the scalar event.
    fn with_key_role(self, key: bool) -> Self {
        if key && self == Self::String {
            Self::Key
        } else {
            self
        }
    }
}

pub(crate) fn plain_scalar(text: &str) -> Kind {
    match text {
        "true" | "True" | "TRUE" | "false" | "False" | "FALSE" => Kind::Boolean,
        "null" | "Null" | "NULL" | "~" => Kind::Null,
        ".nan" | ".NaN" | ".NAN" => Kind::Number,
        _ if is_number(text) => Kind::Number,
        _ => Kind::String,
    }
}

fn is_number(text: &str) -> bool {
    if !matches!(
        text.as_bytes().first(),
        Some(b'+' | b'-' | b'.' | b'0'..=b'9')
    ) {
        return false;
    }
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    if matches!(unsigned, ".inf" | ".Inf" | ".INF") {
        return true;
    }
    if let Some(hex) = text.strip_prefix("0x") {
        return !hex.is_empty() && hex.bytes().all(|byte| byte.is_ascii_hexdigit());
    }
    if let Some(octal) = text.strip_prefix("0o") {
        return !octal.is_empty() && octal.bytes().all(|byte| matches!(byte, b'0'..=b'7'));
    }

    let bytes = unsigned.as_bytes();
    let integer_end = digits_end(bytes, 0);
    let mut end = integer_end;
    if bytes.get(end) == Some(&b'.') {
        end = digits_end(bytes, end + 1);
        if integer_end == 0 && end == 1 {
            return false;
        }
    } else if integer_end == 0 {
        return false;
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        end += 1;
        if matches!(bytes.get(end), Some(b'+' | b'-')) {
            end += 1;
        }
        let exponent_start = end;
        end = digits_end(bytes, end);
        if end == exponent_start {
            return false;
        }
    }

    end == bytes.len()
}

fn digits_end(bytes: &[u8], start: usize) -> usize {
    start
        + bytes[start..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count()
}

/// Zero-width collection boundaries carry structure alone. Scalar tags
/// are a projection of the source spelling and the parser's key role.
pub(crate) fn classify(source: &str, event: &Event) -> Option<Kind> {
    if event.span.is_empty() {
        return None;
    }
    Some(match event.kind {
        EventKind::DocumentStart | EventKind::DocumentEnd => Kind::DocumentMarker,
        EventKind::Directive => Kind::Directive,
        EventKind::Comment => Kind::Comment,
        EventKind::Tag => Kind::Tag,
        EventKind::Anchor => Kind::Anchor,
        EventKind::Alias => Kind::Alias,
        EventKind::BlockHeader => Kind::BlockHeader,
        EventKind::BlockBody(_) => Kind::BlockString,
        EventKind::Scalar(scalar) => {
            let kind = match scalar.style {
                ScalarStyle::Plain => plain_scalar(span_text(source, event.span)),
                ScalarStyle::SingleQuoted | ScalarStyle::DoubleQuoted => Kind::String,
            };
            kind.with_key_role(event.is_key)
        }
        EventKind::SequenceEntry
        | EventKind::FlowEntry
        | EventKind::MappingKey
        | EventKind::MappingValue
        | EventKind::CollectionStart { .. }
        | EventKind::CollectionEnd => Kind::Punctuation,
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Escape {
    SingleQuote,
    Simple,
    Hex8,
    Hex16,
    Hex32,
}

pub(crate) fn quote_escapes(token: &str, mut emit: impl FnMut(usize, usize, Escape)) {
    let bytes = token.as_bytes();
    match bytes.first() {
        Some(b'\'') => {
            let mut at = 1;
            while let Some(relative) = bytes[at..].iter().position(|&byte| byte == b'\'') {
                let start = at + relative;
                at = start + 1;
                if bytes.get(at) != Some(&b'\'') {
                    break;
                }
                at += 1;
                emit(start, at, Escape::SingleQuote);
            }
            return;
        }
        Some(b'"') => {}
        _ => return,
    }
    let mut at = 1;
    while let Some(relative) = bytes[at..].iter().position(|&b| b == b'\\') {
        let start = at + relative;
        at = start + 1;
        let Some(&next) = bytes.get(at) else { break };
        at += 1;
        let (digits, escape) = match next {
            b'\r' | b'\n' => {
                // The escape is the backslash alone. The physical line break
                // remains outside the highlight range in both editors.
                emit(start, start + 1, Escape::Simple);
                continue;
            }
            b'x' => (2, Escape::Hex8),
            b'u' => (4, Escape::Hex16),
            b'U' => (8, Escape::Hex32),
            b'0' | b'a' | b'b' | b't' | b'\t' | b'n' | b'v' | b'f' | b'r' | b'e' | b' ' | b'"'
            | b'/' | b'\\' | b'N' | b'_' | b'L' | b'P' => {
                emit(start, at, Escape::Simple);
                continue;
            }
            _ => continue,
        };
        if bytes
            .get(at..at + digits)
            .is_some_and(|run| run.iter().all(u8::is_ascii_hexdigit))
        {
            at += digits;
            emit(start, at, escape);
        }
    }
}

// Only a separated hash starts a comment. Anchors, tags and plain
// scalars can contain a hash as part of their spelling.
pub(crate) fn skip_trivia(source: &[u8], mut pos: usize) -> usize {
    while let Some(&byte) = source.get(pos) {
        match byte {
            b' ' | b'\t' | b'\r' | b'\n' => pos += 1,
            b'#' if pos == 0 || matches!(source[pos - 1], b' ' | b'\t' | b'\r' | b'\n') => {
                while source.get(pos).is_some_and(|b| !matches!(b, b'\r' | b'\n')) {
                    pos += 1;
                }
            }
            _ => break,
        }
    }
    pos
}

#[cfg(test)]
mod scalar_tests {
    use super::{Kind, plain_scalar, quote_escapes};

    #[test]
    fn numerical_prefixes_preserve_yaml_literals() {
        for text in ["0", "0o77", "0xA", "-.5", "+.INF", ".NaN", "2e-3", "+7"] {
            assert_eq!(plain_scalar(text), Kind::Number, "{text}");
        }
        for text in [
            "", "name", "é", "１", ".", "-", "+", "1e", "0o8", "0x", "v1",
        ] {
            assert_eq!(plain_scalar(text), Kind::String, "{text}");
        }
    }

    #[test]
    fn ordinary_and_unicode_escapes_have_distinct_widths() {
        let source = "\"\\n\\x2A\\u1234\\U0001F375\\t\\xQQ\\\r\n\\\"\"";
        let mut spans = Vec::new();
        quote_escapes(source, |start, end, _| spans.push(&source[start..end]));
        assert_eq!(
            spans,
            [
                "\\n",
                "\\x2A",
                "\\u1234",
                "\\U0001F375",
                "\\t",
                "\\",
                "\\\""
            ]
        );
    }
}
