//! Percent parameters, FOR variables and delimited environment expansions.

use memchr::{memchr, memchr2};

use super::{Part, Sink};
use crate::ascii;

pub(super) fn loop_bit(name: u8) -> u64 {
    // ASCII letters occupy 58 successive byte values and are case sensitive.
    if name.is_ascii_alphabetic() {
        1 << (name - b'A')
    } else {
        0
    }
}

// In %%~ff the second f is the loop variable, even when followed by text
// that could also be read as modifiers. Prefer a name in the current loop.
fn modified(bytes: &[u8], names: Option<u64>) -> Option<usize> {
    let mut pos = 1; // after ~
    let mut last_name = None;
    while let Some(&ch) = bytes.get(pos) {
        if names.is_some_and(|set| set & loop_bit(ch) != 0) {
            last_name = Some(pos + 1);
        }
        if !b"fdpnxsatz".contains(&ch.to_ascii_lowercase()) {
            break;
        }
        pos += 1;
    }
    if bytes.get(pos) == Some(&b'$') {
        pos += 1 + ascii::word_len(&bytes[pos + 1..]);
        if bytes.get(pos) != Some(&b':') {
            return last_name;
        }
        pos += 1;
    } else if last_name.is_some() {
        return last_name;
    }
    let ch = *bytes.get(pos)?;
    (ch.is_ascii_digit() || names.is_some() && ch.is_ascii_alphabetic()).then_some(pos + 1)
}

fn parameter(bytes: &[u8], names: Option<u64>) -> Option<(Part, usize, usize)> {
    let repeat = bytes.get(1) == Some(&b'%');
    let (part, marker, active) = if repeat {
        (Part::LoopParameter, 2, Some(names?))
    } else {
        (Part::Parameter, 1, None)
    };
    let len = match *bytes.get(marker)? {
        b'~' => modified(&bytes[marker..], active)?,
        b'*' if !repeat => 1,
        ch if ch.is_ascii_digit() || repeat && ch.is_ascii_alphabetic() => 1,
        _ => return None,
    };
    Some((part, marker, marker + len))
}

/// Consume at least the opening marker. A failed search for a terminator
/// stops at the next quote or physical line break.
pub(super) fn scan(
    tail: &str,
    at: usize,
    names: Option<u64>,
    embedded: bool,
    sink: &mut impl Sink<Part>,
) -> usize {
    let bytes = tail.as_bytes();
    let mark = bytes[0];
    if mark == b'%' {
        if let Some((part, marker, len)) = parameter(bytes, names) {
            if !embedded {
                sink.token(Part::Reference, at..at + len);
            }
            sink.token(part, at..at + len);
            sink.token(Part::Sigil, at..at + marker);
            return len;
        }
        if bytes.get(1) == Some(&b'%') {
            sink.token(Part::Escape, at..at + 2);
            return 2;
        }
    }
    let Some(end) = memchr2(mark, b'"', &bytes[1..]).map(|i| i + 1) else {
        return 1;
    };
    if bytes[end] != mark || end == 1 {
        return 1;
    }
    let name_end = memchr(b':', &bytes[1..end]).map_or(end, |n| n + 1);
    let name = &tail[1..name_end];
    if name.is_empty() || name.trim_ascii() != name || name.contains('=') {
        return 1;
    }

    let range = at..at + end + 1;
    if !embedded {
        if name_end == end
            && matches!(
                ascii::lowercase(name, &mut [0; 24]),
                Some(
                    "cd" | "date"
                        | "time"
                        | "errorlevel"
                        | "random"
                        | "cmdcmdline"
                        | "cmdextversion"
                        | "highestnumanodenumber"
                        | "__appdir__"
                        | "__cd__"
                )
            )
        {
            sink.token(Part::System, range.clone());
        }
        sink.token(Part::Reference, range.clone());
    }
    sink.token(Part::Variable, range);
    sink.token(Part::VariableStart, at..at + 1);
    if name_end < end {
        modifier(&bytes[name_end..end], at + name_end, sink);
    }
    sink.token(Part::VariableEnd, at + end..at + end + 1);
    end + 1
}

fn modifier(bytes: &[u8], start: usize, sink: &mut impl Sink<Part>) {
    let end = start + bytes.len();
    if bytes.starts_with(b":~") {
        sink.token(Part::Substring, start..end);
        sink.token(Part::Separator, start..start + 2);
        let mut at = start + 2;
        for (i, offset) in bytes[2..].splitn(2, |&b| b == b',').enumerate() {
            if i != 0 {
                sink.token(Part::Separator, at..at + 1);
                at += 1;
            }
            let digits = offset
                .strip_prefix(b"-")
                .or_else(|| offset.strip_prefix(b"+"))
                .unwrap_or(offset);
            if !digits.is_empty() && digits.iter().all(u8::is_ascii_digit) {
                sink.token(Part::Numeric, at..at + offset.len());
            }
            at += offset.len();
        }
        return;
    }
    sink.token(Part::Substitution, start..end);
    sink.token(Part::Separator, start..start + 1);
    if let Some(eq) = memchr(b'=', bytes) {
        sink.token(Part::Replacement, start + 1..start + eq);
        sink.token(Part::Separator, start + eq..start + eq + 1);
        sink.token(Part::Replacement, start + eq + 1..end);
    } else {
        sink.token(Part::Replacement, start + 1..end);
    }
}
