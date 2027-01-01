use std::ops::Range;

use crate::{ascii, code};

use super::Part;

/// The identifier forms use a backtick or Unicode angle brackets. The
/// enclosing record owns the delimiters, unlike a standalone quoted name.
pub(super) fn quoted(
    text: &str,
    start: usize,
    mut escape: impl FnMut(Range<usize>),
) -> (Range<usize>, usize) {
    let bytes = text.as_bytes();
    let (mut pos, close) = if text[start..].starts_with('⟨') {
        (start + '⟨'.len_utf8(), "⟩")
    } else {
        (start + 1, &text[start..start + 1])
    };
    let begin = pos;
    while let Some(n) = memchr::memchr2(b'\\', close.as_bytes()[0], &bytes[pos..]) {
        pos += n;
        if bytes[pos] == b'\\' {
            let end = ascii::next_char(text, pos + 1);
            if end > pos + 1 {
                escape(pos..end);
            }
            pos = end;
        } else if text[pos..].starts_with(close) {
            return (begin..pos, pos + close.len());
        } else {
            pos = ascii::next_char(text, pos);
        }
    }
    (begin..bytes.len(), bytes.len())
}

pub(super) fn regex_end(bytes: &[u8], start: usize) -> usize {
    let mut at = start + 1;
    let mut class = false;
    while let Some(&c) = bytes.get(at) {
        match c {
            b'\n' | b'\r' => break,
            b'\\' if !matches!(bytes.get(at + 1), None | Some(b'\r' | b'\n')) => at += 1,
            b'[' => class = true,
            b']' => class = false,
            b'/' if !class => {
                at += 1;
                while bytes.get(at).is_some_and(u8::is_ascii_lowercase) {
                    at += 1;
                }
                break;
            }
            _ => {}
        }
        at += 1;
    }
    at
}

pub(super) fn number(bytes: &[u8], start: usize) -> (Part<'static>, usize) {
    let end = code::number_end(bytes, start, false);
    let decimal = bytes[start..end]
        .iter()
        .any(|b| matches!(b, b'.' | b'e' | b'E'));
    let suffix = &bytes[end..];
    if !decimal && let Some(to) = duration_end(bytes, end) {
        return (Part::Duration, to);
    }
    let stop = end + ascii::word_len(suffix);
    match &bytes[end..stop] {
        b"dec" | b"bigdec" | b"f" | b"f16" | b"f32" | b"f64" => (Part::Decimal, stop),
        b"i8" | b"i16" | b"i32" | b"i64" | b"u8" | b"u16" | b"u32" | b"u64" if !decimal => {
            (Part::Integer, stop)
        }
        _ if decimal => (Part::Decimal, end),
        _ => (Part::Integer, end),
    }
}

fn duration_end(bytes: &[u8], mut at: usize) -> Option<usize> {
    let mut last = None;
    loop {
        at += ascii::skip_spaces(&bytes[at..]);
        let rest = &bytes[at..];
        at += match rest {
            [b'n' | b'u' | b'm', b's', ..] => 2,
            _ if rest.starts_with("µs".as_bytes()) => "µs".len(),
            [b's' | b'm' | b'h' | b'd' | b'w' | b'y', ..] => 1,
            _ => return last,
        };
        match bytes.get(at) {
            Some(b'0'..=b'9') => {
                last = Some(at);
                at = code::digits(bytes, at, 10);
            }
            Some(b'a'..=b'z' | b'A'..=b'Z' | b'_') => return last,
            _ => return Some(at),
        }
    }
}

pub(super) fn version_end(bytes: &[u8], at: usize) -> Option<usize> {
    if bytes.get(at) != Some(&b'<') {
        return None;
    }
    let mut pos = at + 1;
    for _ in 0..3 {
        if !bytes.get(pos).is_some_and(u8::is_ascii_digit) {
            break;
        }
        pos = code::digits(bytes, pos, 10);
        match bytes.get(pos) {
            Some(b'>') => return Some(pos + 1),
            Some(b'.') => pos += 1,
            _ => break,
        }
    }
    None
}
