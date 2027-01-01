//! Common boundaries in code-like languages. These helpers return absolute
//! byte offsets. The caller owns dispatch, dialect rules and token roles.

use crate::ascii::{next_char, word_len};

/// The scanner checks the first character. Fast-forward through ASCII
/// runs and only decode Unicode at the end of a run.
#[inline]
pub(crate) fn ident_end(source: &str, mut at: usize, extra: &[u8]) -> usize {
    let bytes = source.as_bytes();
    loop {
        at += word_len(&bytes[at..]);
        let Some(&byte) = bytes.get(at) else {
            return at;
        };
        if byte.is_ascii() {
            if !extra.contains(&byte) {
                return at;
            }
            at += 1;
        } else {
            let ch = source[at..].chars().next().unwrap();
            if !unicode_ident::is_xid_continue(ch) {
                return at;
            }
            at += ch.len_utf8();
        }
    }
}

/// Return the start of nonempty indentation immediately before a token.
pub(crate) fn indent_start(bytes: &[u8], at: usize) -> Option<usize> {
    let mut start = at;
    while start > 0 && matches!(bytes[start - 1], b' ' | b'\t') {
        start -= 1;
    }
    (start < at && (start == 0 || matches!(bytes[start - 1], b'\r' | b'\n'))).then_some(start)
}

/// Start at the opening slash. An unfinished block consumes the rest of the file.
pub(crate) fn block_comment_end(bytes: &[u8], start: usize, nested: bool) -> usize {
    let mut at = start + 2;
    if !nested {
        return memchr::memmem::find(&bytes[at..], b"*/").map_or(bytes.len(), |n| at + n + 2);
    }
    let mut depth = 1usize;
    while let Some(delta) = memchr::memchr2(b'/', b'*', &bytes[at..]) {
        at += delta;
        match bytes.get(at..at + 2) {
            Some(b"/*") => depth += 1,
            Some(b"*/") => {
                depth -= 1;
                if depth == 0 {
                    return at + 2;
                }
            }
            _ => {
                at += 1;
                continue;
            }
        }
        at += 2;
    }
    bytes.len()
}

/// Scan digits after a dialect-specific prefix. Ignore separators inside
/// a literal and leave trailing underscores for the caller.
#[inline]
pub(crate) fn digits(bytes: &[u8], mut at: usize, radix: u8) -> usize {
    let mut end = at;
    while let Some(&byte) = bytes.get(at) {
        if byte != b'_' {
            if !(byte.wrapping_sub(b'0') < radix.min(10)
                || (radix == 16 && byte.is_ascii_hexdigit()))
            {
                break;
            }
            end = at + 1;
        }
        at += 1;
    }
    end
}

/// Start at a digit or a dot before a digit. Leave type suffixes and
/// ambiguous trailing dots (member access, ranges) for the dialect.
pub(crate) fn number_end(bytes: &[u8], start: usize, hex_float: bool) -> usize {
    let radix = match bytes.get(start..start + 2) {
        Some(b"0x" | b"0X") => 16,
        Some(b"0b" | b"0B") => 2,
        Some(b"0o" | b"0O") => 8,
        _ => 10,
    };
    let first = if radix == 10 { start } else { start + 2 };
    let integer = digits(bytes, first, radix);
    let fallback = if integer == first { start + 1 } else { integer };
    if radix != 10 && !(hex_float && radix == 16) {
        return fallback;
    }
    let dot = bytes.get(integer) == Some(&b'.');
    let fraction = integer + usize::from(dot);
    let mut tail = if dot && bytes.get(fraction) != Some(&b'_') {
        digits(bytes, fraction, radix)
    } else {
        fraction
    };
    if integer == first && tail == fraction {
        return fallback;
    }
    // Hex floats require an exponent. Without one, leave the dot and
    // following identifier to the member access scanner.
    let mantissa = if radix == 10 && tail > fraction {
        tail
    } else {
        fallback
    };
    let exponent = if radix == 16 { b'p' } else { b'e' };
    if bytes
        .get(tail)
        .is_some_and(|b| b.eq_ignore_ascii_case(&exponent))
    {
        tail += 1;
        if matches!(bytes.get(tail), Some(b'+' | b'-')) {
            tail += 1;
        }
        if bytes.get(tail).is_some_and(u8::is_ascii_digit) {
            return digits(bytes, tail, 10);
        }
    }
    mantissa
}

/// A backslash and its escaped character, including JVM Unicode escapes.
pub(crate) fn escaped_end(source: &str, start: usize) -> usize {
    let bytes = source.as_bytes();
    let mut at = start + 1;
    if bytes.get(at) != Some(&b'u') {
        return next_char(source, at);
    }
    while bytes.get(at) == Some(&b'u') {
        at += 1;
    }
    crate::escape::hex(bytes, at, 4)
}

/// Simple single-line literals. Only a quote or line break can end the
/// literal. Skipping one byte after a backslash is enough for ASCII search.
pub(crate) fn quoted_end(source: &str, start: usize) -> usize {
    let bytes = source.as_bytes();
    let quote = bytes[start];
    let mut at = start + 1;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'\r' | b'\n' => return at,
            b'\\' if !matches!(bytes.get(at + 1), None | Some(b'\n' | b'\r')) => at += 2,
            _ if byte == quote => return at + 1,
            _ => at += 1,
        }
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_cross_ascii_unicode_and_extra_bytes() {
        let source = "x.very_long_ascii_prefix$名cafe\u{301}😀";
        assert_eq!(
            &source[2..ident_end(source, 2, b"$")],
            "very_long_ascii_prefix$名cafe\u{301}"
        );
        assert_eq!(
            &source[2..ident_end(source, 2, b"")],
            "very_long_ascii_prefix"
        );
    }

    #[test]
    fn numbers_leave_suffixes_ranges_and_incomplete_exponents_alone() {
        for (input, expected) in [
            ("1..2", "1"),
            ("1.foo", "1"),
            ("1.e-2f", "1.e-2"),
            (".5E3", ".5E3"),
            ("0x1.aP+12D", "0x1.aP+12"),
            ("0x.8p1", "0x.8p1"),
            ("0xF.compare", "0xF"),
            ("0b001_010L", "0b001_010"),
            ("0o7718", "0o771"),
            ("123e+", "123"),
            ("0x", "0"),
            ("12_", "12"),
        ] {
            assert_eq!(&input[..number_end(input.as_bytes(), 0, true)], expected);
        }
        assert_eq!(number_end(b"0xf.face", 0, false), 3);
    }

    #[test]
    fn comments_quotes_and_escapes_recover_at_their_own_boundaries() {
        let comment = b"/*/* **/ */!";
        assert_eq!(block_comment_end(comment, 0, false), 8);
        assert_eq!(block_comment_end(comment, 0, true), 11);
        assert_eq!(block_comment_end(&comment[..10], 0, true), 10);
        assert_eq!(escaped_end("\\uuu0041b", 0), 8);
        assert_eq!(escaped_end("\\😀", 0), 5);
        assert_eq!(escaped_end("\\", 0), 1);
        assert_eq!(quoted_end("'\\'x'!", 0), 5);
        assert_eq!(quoted_end("\"x\\\r\nnext", 0), 3);
        assert_eq!(quoted_end("\"\\😀", 0), 6);
    }
}
