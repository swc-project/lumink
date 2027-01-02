//! Byte searches shared by lexical scanners. Only consume complete ASCII prefixes.

use swc_next_simd::prelude::{SimdPartialEq, SimdPartialOrd, u8x16};

/// Length up to the first line ending, without consuming the CR or LF.
#[inline]
pub(crate) fn line_end(bytes: &[u8]) -> usize {
    memchr::memchr2(b'\r', b'\n', bytes).unwrap_or(bytes.len())
}

/// Advance past one character, leaving EOF unchanged.
#[inline]
pub(crate) fn next_char(source: &str, at: usize) -> usize {
    at + source[at..].chars().next().map_or(0, char::len_utf8)
}

#[inline]
pub(crate) fn skip_spaces(bytes: &[u8]) -> usize {
    let mut start = 0;
    while start < bytes.len() && matches!(bytes[start], b' ' | b'\t') {
        start += 1;
    }
    start
}

/// Borrow lowercase keywords directly and fold mixed case into a fixed
/// buffer sized for the vocabulary. Longer identifiers cannot match.
#[inline]
pub(crate) fn lowercase<'a>(word: &'a str, scratch: &'a mut [u8]) -> Option<&'a str> {
    let buf = scratch.get_mut(..word.len())?;
    if !word.as_bytes().iter().any(u8::is_ascii_uppercase) {
        return Some(word);
    }
    for (dst, src) in buf.iter_mut().zip(word.bytes()) {
        *dst = src.to_ascii_lowercase();
    }
    std::str::from_utf8(buf).ok()
}

/// Length of the leading `[A-Za-z0-9_]` run. The caller decides which first
/// characters are legal and how to handle non-ASCII identifiers.
#[inline]
pub(crate) fn word_len(bytes: &[u8]) -> usize {
    let mut offset = 0;
    if cfg!(any(
        target_arch = "x86_64",
        all(target_arch = "aarch64", target_feature = "neon"),
        all(target_arch = "wasm32", target_feature = "simd128"),
    )) {
        for &block in bytes.as_chunks::<16>().0 {
            let b = u8x16::from_array(block);
            let lower = b | u8x16::splat(0x20);
            let letters = (lower - u8x16::splat(b'a')).simd_lt(u8x16::splat(26));
            let digits = (b - u8x16::splat(b'0')).simd_lt(u8x16::splat(10));
            let word = letters | digits | b.simd_eq(u8x16::splat(b'_'));
            if let Some(end) = (!word).first_set() {
                return offset + end;
            }
            offset += u8x16::LEN;
        }
    }
    while offset < bytes.len() && (bytes[offset].is_ascii_alphanumeric() || bytes[offset] == b'_') {
        offset += 1;
    }
    offset
}

#[cfg(test)]
mod tests {
    use super::{lowercase, word_len};

    #[test]
    fn keyword_folding_only_writes_to_scratch_for_mixed_case() {
        let mut scratch = [0; 6];
        assert_eq!(lowercase("return", &mut scratch), Some("return"));
        assert_eq!(lowercase("toolong", &mut scratch), None);
        assert_eq!(scratch, [0; 6]);
        assert_eq!(lowercase("ÉchoX", &mut scratch), Some("Échox"));
        assert_eq!(scratch, "Échox".as_bytes());
    }

    #[test]
    fn word_boundaries_match_the_scalar_rule_in_every_lane_and_tail() {
        let mut bytes = [b'_'; 35];
        for index in 0..bytes.len() {
            for byte in 0..=u8::MAX {
                bytes[index] = byte;
                let expected = if byte.is_ascii_alphanumeric() || byte == b'_' {
                    bytes.len()
                } else {
                    index
                };
                assert_eq!(word_len(&bytes), expected, "byte {byte} at {index}");
            }
            bytes[index] = b'_';
        }
    }
}
