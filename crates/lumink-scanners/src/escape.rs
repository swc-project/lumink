//! Escape boundaries stop at the first non-digit even on incomplete input.

use crate::ascii;

pub(crate) fn hex(bytes: &[u8], start: usize, limit: usize) -> usize {
    start
        + bytes[start..]
            .iter()
            .take(limit)
            .take_while(|b| b.is_ascii_hexdigit())
            .count()
}

pub(crate) fn octal(bytes: &[u8], start: usize, limit: usize) -> usize {
    start
        + bytes[start..]
            .iter()
            .take(limit)
            .take_while(|b| matches!(b, b'0'..=b'7'))
            .count()
}

/// C-style escapes with at most two hex digits or three octal digits.
pub(crate) fn c_style(source: &str, slash: usize) -> usize {
    let bytes = source.as_bytes();
    match bytes.get(slash + 1) {
        Some(b'x') => hex(bytes, slash + 2, 2),
        Some(b'u') => hex(bytes, slash + 2, 4),
        Some(b'U') => hex(bytes, slash + 2, 8),
        Some(b'0'..=b'7') => octal(bytes, slash + 1, 3),
        _ => ascii::next_char(source, slash + 1),
    }
}
