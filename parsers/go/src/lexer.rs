//! Scan byte ranges once. Comments go to the sink, inserted semicolons
//! go to the grammar, and only physical tokens have a source span.

use crate::token::{Keyword, Operator as O, TokenKind as K};
use swc_next_simd::prelude::{SimdPartialEq, mask8x16, u8x16};
use unic_ucd_category::GeneralCategory;

use crate::{Token, TokenId};

// Grammar lookahead reads the kind, and consumes the ID by value.
// Keep the two fields together without three padding bytes per terminal.
#[derive(Clone, Copy)]
#[repr(C, packed)]
pub(super) struct Lexeme {
    pub kind: K,
    pub id: TokenId,
}

pub(super) fn scan(source: &str) -> (Vec<Token>, Vec<Lexeme>) {
    let mut spans = Vec::with_capacity(source.len() / 4);
    let mut input = Vec::with_capacity(source.len() / 4);
    let mut offset = if source.starts_with('\u{feff}') { 3 } else { 0 };
    // Only a line break or EOF needs the semicolon rule. Keep the last
    // non-comment kind so ordinary tokens don't need a property lookup.
    let mut previous = K::Invalid;
    let mut no_block_end = false;
    let bytes = source.as_bytes();
    while offset < bytes.len() {
        let tail = &bytes[offset..];
        let b = tail[0];
        // Most tokens can bypass the four-way whitespace check.
        if b <= b' ' && matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
            offset += 1;
            if b == b'\n' {
                if previous.ends_statement() {
                    input.push(SEMICOLON);
                    previous = K::Semicolon;
                }
                // Skip indentation without revisiting the semicolon check.
                // Other control bytes still go through error recovery.
                offset += tail[1..]
                    .iter()
                    .take_while(|&&byte| matches!(byte, b' ' | b'\t'))
                    .count();
            }
            continue;
        }
        let id = spans.len() as TokenId;
        let scanned = match LEAD[b as usize] {
            Lead::Single(op) => Ok((op.into(), 1)),
            lead => variable_token(source, offset, lead, no_block_end),
        };
        let (kind, len, recovered) = match scanned {
            Ok((K::Comment, len)) => {
                if tail[1] == b'*' && previous.ends_statement() && tail[..len].contains(&b'\n') {
                    input.push(SEMICOLON);
                    previous = K::Semicolon;
                }
                (K::Comment, len, false)
            }
            Ok((kind, len)) => {
                input.push(Lexeme { kind, id });
                previous = kind;
                (kind, len, false)
            }
            Err(at) => {
                let (kind, len) = malformed(&source[offset..], at);
                if kind == K::Comment {
                    // A failed search for */ rules out all later terminators.
                    // Keep the declaration preceding the damaged comment.
                    no_block_end = true;
                    if previous.ends_statement() {
                        input.push(SEMICOLON);
                    }
                }
                input.push(Lexeme {
                    kind: K::Invalid,
                    id,
                });
                previous = kind;
                (kind, len, true)
            }
        };
        spans.push(Token {
            span: (offset as u32..(offset + len) as u32).into(),
            role: None,
            structural_role: None,
            recovered,
            kind,
        });
        offset += len;
    }
    if previous.ends_statement() {
        input.push(SEMICOLON);
    }
    (spans, input)
}

const SEMICOLON: Lexeme = Lexeme {
    kind: K::Semicolon,
    id: TokenId::MAX,
};

// Keep the lexical category for damaged literals, but pass an invalid
// terminal to the grammar so an incomplete binding cannot escape.
#[cold]
fn malformed(source: &str, at: usize) -> (K, usize) {
    let line = || source.find('\n').unwrap_or(source.len());
    match source.as_bytes() {
        [b'/', b'*', ..] => (K::Comment, line()),
        [b'`', ..] => (K::String, line()),
        [quote @ (b'"' | b'\''), ..] => {
            let mut escaped = false;
            let kind = if *quote == b'"' { K::String } else { K::Rune };
            for (i, b) in source.bytes().enumerate().skip(1) {
                if b == b'\n' {
                    return (kind, i);
                }
                if b == *quote && !escaped {
                    return (kind, i + 1);
                }
                escaped = !escaped && b == b'\\';
            }
            (kind, source.len())
        }
        [b'0'..=b'9' | b'.', ..] => {
            let len = source.as_bytes()[at..]
                .iter()
                .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
                .count();
            (K::Integer, (at + len).max(1))
        }
        _ => (K::Invalid, source.chars().next().unwrap().len_utf8()),
    }
}

#[derive(Clone, Copy)]
enum Lead {
    Ident,
    Digit,
    Prefix(O),
    Other,
    Single(O),
}

// Classify ASCII bytes without constructing a string for each token.
// Identifiers containing non-ASCII bytes still use Unicode categories.
const LEAD: [Lead; 256] = {
    let mut table = [Lead::Other; 256];
    let mut i = 0;
    while i < table.len() {
        let byte = i as u8;
        table[i] = match byte {
            b'_' | b'a'..=b'z' | b'A'..=b'Z' | 128.. => Lead::Ident,
            b'0'..=b'9' => Lead::Digit,
            b'/' => Lead::Other,
            _ => match O::from_bytes(&[byte]) {
                Some(op) => Lead::Single(op),
                None => Lead::Other,
            },
        };
        i += 1;
    }
    // Only prefixes of longer spellings need lookahead. This includes
    // the dot in "..." but leaves slash on the comment path.
    let mut i = 0;
    while i < O::SPELLINGS.len() {
        let text = O::SPELLINGS[i].0;
        let first = text[0] as usize;
        if text.len() > 1
            && let Lead::Single(op) = table[first]
        {
            table[first] = Lead::Prefix(op);
        }
        i += 1;
    }
    table
};

// Extend a single-character operator with one byte of lookahead. The
// same table handles the third byte of <<=, >>= and &^=.
const EXTEND: [[Option<O>; 256]; O::SPELLINGS.len()] = {
    let mut table = [[None; 256]; O::SPELLINGS.len()];
    let mut i = 0;
    while i < O::SPELLINGS.len() {
        let (text, op) = O::SPELLINGS[i];
        if let [prefix @ .., last] = text
            && !prefix.is_empty()
            && !matches!(op, O::Ellipsis)
        {
            let first = O::from_bytes(prefix).unwrap();
            table[first as usize][*last as usize] = Some(op);
        }
        i += 1;
    }
    table
};

// Bit n in row b means a keyword of length n can start with byte b.
const KEYWORD_LENGTHS: [u16; 256] = {
    let mut table = [0; 256];
    let mut i = 0;
    while i < Keyword::SPELLINGS.len() {
        let word = Keyword::SPELLINGS[i].0;
        assert!(word.len() < u16::BITS as usize);
        table[word[0] as usize] |= 1 << word.len();
        i += 1;
    }
    table
};

const IDENT: [bool; 256] = {
    let mut table = [false; 256];
    let mut byte = 0_u8;
    while byte.is_ascii() {
        table[byte as usize] = byte.is_ascii_alphanumeric() || byte == b'_';
        byte += 1;
    }
    table
};

// On targets with native byte swizzles, each low nibble selects a bit
// set of allowed high nibbles. Non-ASCII bytes select a zero bit so the
// caller can check Unicode categories at the first such byte.
#[inline]
fn identifier_boundaries(b: u8x16) -> mask8x16 {
    cfg_select! {
        any(
            all(target_arch = "aarch64", target_endian = "little", target_feature = "neon"),
            all(target_arch = "wasm32", target_feature = "simd128"),
        ) => {
            const HIGH_BIT: u8x16 = u8x16::from_array([
                1, 2, 4, 8, 16, 32, 64, 128, 0, 0, 0, 0, 0, 0, 0, 0,
            ]);
            const ALLOWED_BY_LOW: u8x16 = {
                let mut table = [0; 16];
                let mut byte = 0;
                while byte < 128 {
                    if IDENT[byte] {
                        table[byte & 15] |= 1 << (byte >> 4);
                    }
                    byte += 1;
                }
                u8x16::from_array(table)
            };
            let bit = HIGH_BIT.swizzle_dyn(b >> 4);
            let allowed = ALLOWED_BY_LOW.swizzle_dyn(b & u8x16::splat(15));
            (bit & allowed).simd_eq(u8x16::splat(0))
        }
        _ => {
            use swc_next_simd::prelude::SimdPartialOrd;
            let folded = b | u8x16::splat(32);
            let not_alpha = (folded - u8x16::splat(b'a')).simd_gt(u8x16::splat(25));
            let not_digit = (b - u8x16::splat(b'0')).simd_gt(u8x16::splat(9));
            not_alpha & not_digit & b.simd_ne(u8x16::splat(b'_'))
        }
    }
}

// A block covers most ASCII identifiers and their terminator. Check the
// byte at the boundary before accepting it, since a non-ASCII letter or
// decimal digit can continue the identifier. The tail handles both Unicode
// and short slices, including a partial block at EOF.
#[inline]
fn identifier_len(source: &str, start: usize) -> usize {
    let bytes = &source.as_bytes()[start..];
    let Some(chunk) = bytes.first_chunk::<16>() else {
        return identifier_tail(source, start, 0);
    };
    let b = u8x16::from_array(*chunk);
    let boundaries = identifier_boundaries(b);
    match boundaries.first_set() {
        Some(end) if bytes[end].is_ascii() => end,
        other => identifier_tail(source, start, other.unwrap_or(16)),
    }
}

fn identifier_tail(source: &str, start: usize, mut end: usize) -> usize {
    let bytes = &source.as_bytes()[start..];
    while let Some(&b) = bytes.get(end) {
        if IDENT[b as usize] {
            end += 1;
        } else if !b.is_ascii() {
            let ch = source[start + end..].chars().next().unwrap();
            let category = GeneralCategory::of(ch);
            if !category.is_letter() && !(end > 0 && category == GeneralCategory::DecimalNumber) {
                break;
            }
            end += ch.len_utf8();
        } else {
            break;
        }
    }
    end
}

#[inline]
fn variable_token(
    source: &str,
    start: usize,
    lead: Lead,
    no_block_end: bool,
) -> Result<(K, usize), usize> {
    let bytes = &source.as_bytes()[start..];
    match lead {
        Lead::Prefix(op) => {
            let Some(&next) = bytes.get(1) else {
                return Ok((op.into(), 1));
            };
            if op == O::Dot {
                if next.is_ascii_digit() {
                    return number(bytes);
                }
                if next == b'.' && bytes.get(2) == Some(&b'.') {
                    return Ok((K::Ellipsis, 3));
                }
                return Ok((K::Dot, 1));
            }
            let Some(pair) = EXTEND[op as usize][next as usize] else {
                return Ok((op.into(), 1));
            };
            if let Some(&third) = bytes.get(2)
                && let Some(triple) = EXTEND[pair as usize][third as usize]
            {
                return Ok((triple.into(), 3));
            }
            return Ok((pair.into(), 2));
        }
        Lead::Digit => return number(bytes),
        Lead::Ident => {
            let end = identifier_len(source, start);
            if end == 0 {
                return Err(0);
            }
            if end < u16::BITS as usize
                && KEYWORD_LENGTHS[bytes[0] as usize] & (1 << end) != 0
                && let Some(kw) = Keyword::from_bytes(&bytes[..end])
            {
                return Ok((kw.into(), end));
            }
            return Ok((K::Ident, end));
        }
        _ => {}
    }
    match bytes[0] {
        b'/' => match bytes.get(1) {
            Some(b'/') => Ok((K::Comment, line_len(bytes))),
            Some(b'*') if no_block_end => Err(0),
            Some(b'*') => Ok((
                K::Comment,
                source[start + 2..].find("*/").ok_or(0usize)? + 4,
            )),
            Some(b'=') => Ok((K::QuoAssign, 2)),
            _ => Ok((K::Quo, 1)),
        },
        b'`' => Ok((
            K::String,
            source[start + 1..].find('`').ok_or(bytes.len())? + 2,
        )),
        quote @ (b'"' | b'\'') => {
            let kind = if quote == b'"' { K::String } else { K::Rune };
            Ok((kind, quoted(&source[start..], quote)?))
        }
        _ => Err(0),
    }
}

#[inline]
fn line_len(bytes: &[u8]) -> usize {
    let mut i = 0;
    while let Some(chunk) = bytes[i..].first_chunk::<16>() {
        let b = u8x16::from_array(*chunk);
        if let Some(offset) = b.simd_eq(u8x16::splat(b'\n')).first_set() {
            return i + offset;
        }
        i += 16;
    }
    i + bytes[i..].iter().take_while(|&&b| b != b'\n').count()
}

fn quoted(source: &str, quote: u8) -> Result<usize, usize> {
    let bytes = source.as_bytes();
    let mut i = 1;
    let mut count = 0;
    while let Some(&b) = bytes.get(i) {
        if b == quote {
            if quote != b'"' && count != 1 {
                return Err(0);
            }
            return Ok(i + 1);
        }
        if b == b'\n' {
            return Err(i);
        }
        count += 1;
        if b != b'\\' {
            i += if b.is_ascii() {
                1
            } else {
                source[i..].chars().next().unwrap().len_utf8()
            };
            continue;
        }
        i += 1;
        let (width, radix) = match bytes.get(i).ok_or(i)? {
            b'x' => (2, 16),
            b'u' => (4, 16),
            b'U' => (8, 16),
            b'0'..=b'7' => {
                i -= 1;
                (3, 8)
            }
            b'a' | b'b' | b'f' | b'n' | b'r' | b't' | b'v' | b'\\' => (0, 0),
            &b if b == quote => (0, 0),
            _ => return Err(0),
        };
        i += 1;
        if width != 0 {
            let Some(digits) = source.get(i..i + width) else {
                return Err(i);
            };
            if digits.starts_with('+') {
                return Err(i);
            }
            let value = u32::from_str_radix(digits, radix).map_err(|_| i)?;
            if radix == 8 && value > 255 {
                return Err(i);
            }
            char::from_u32(value).ok_or(i)?;
            i += width;
        }
    }
    Err(i)
}

fn number(bytes: &[u8]) -> Result<(K, usize), usize> {
    let base = match bytes {
        [b'0', b'x' | b'X', ..] => 16,
        [b'0', b'o' | b'O', ..] => 8,
        [b'0', b'b' | b'B', ..] => 2,
        _ => 10,
    };
    let mut i = if base == 10 { 0 } else { 2 };
    let mut kind = K::Integer;
    let mut digits = 0;
    let mut legacy_invalid = false;
    let mut separator = false;
    while let Some(&b) = bytes.get(i) {
        match b {
            b'_' if !separator && i != 0 && bytes[i - 1] != b'.' => separator = true,
            b'.' if kind == K::Integer && base >= 10 && !separator => kind = K::Float,
            b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F' if (b as char).is_digit(base) => {
                digits += 1;
                legacy_invalid |= b == b'8' || b == b'9';
                separator = false;
            }
            b'0'..=b'9' => return Err(i),
            b'_' => return Err(i),
            b'.' if base < 10 => return Err(i),
            _ => break,
        }
        i += 1;
    }
    if separator {
        return Err(i);
    }
    if digits == 0 {
        return Err(i);
    }
    match bytes.get(i) {
        Some(b'p' | b'P') if base != 16 => {
            return Err(i);
        }
        Some(b'e' | b'E') if base < 10 => {
            return Err(i);
        }
        _ => {}
    }
    let exponent = if base == 16 { b'p' } else { b'e' };
    if base >= 10
        && bytes
            .get(i)
            .is_some_and(|b| b.to_ascii_lowercase() == exponent)
    {
        kind = K::Float;
        i += 1;
        if matches!(bytes.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        let start = i;
        while let Some(&b) = bytes.get(i) {
            match b {
                b'0'..=b'9' => separator = false,
                b'_' if i != start && !separator => separator = true,
                b'_' => return Err(i),
                _ => break,
            }
            i += 1;
        }
        if start == i {
            return Err(i);
        }
        if separator {
            return Err(i);
        }
    } else if base == 16 && kind == K::Float {
        return Err(i);
    }
    if bytes.get(i) == Some(&b'i') {
        kind = K::Imag;
        i += 1;
    }
    if base == 10 && bytes[0] == b'0' && kind == K::Integer && legacy_invalid {
        return Err(i);
    }
    Ok((kind, i))
}

#[test]
fn identifier_boundaries_match_the_scalar_table_in_every_lane() {
    for seed in 0..=u8::MAX {
        let bytes = std::array::from_fn(|i| seed.wrapping_add((i * 17) as u8));
        let boundaries = identifier_boundaries(u8x16::from_array(bytes));
        assert_eq!(boundaries.to_array(), bytes.map(|b| !IDENT[b as usize]));
    }
}
