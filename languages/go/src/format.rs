//! Go format grammar and literal positions used by gopls v0.24.0.
//!
//! Reference: golang.org/x/tools at 24a65270771e, internal/fmtstr/parse.go
//! and internal/astutil/stringlit.go. Argument identities do not affect ranges.

use std::ops::Range;

/// Returns source byte ranges for formatting operations other than percent verbs.
pub(super) fn ranges(literal: &str) -> Option<Vec<Range<usize>>> {
    let quote = *literal.as_bytes().first()?;
    if !matches!(quote, b'"' | b'`') || literal.as_bytes().last() != Some(&quote) {
        return None;
    }
    let body = literal.get(1..literal.len() - 1)?;
    if body.contains('\n') {
        return None;
    }
    if !body.contains(['\\', '\r']) {
        if body.as_bytes().contains(&quote) {
            return None;
        }
        return operations(body.as_bytes(), |offset| offset + 1);
    }
    let value = unquote(body, quote)?;
    operations(&value, source_offsets(body, quote))
}

fn operations(value: &[u8], mut offset: impl FnMut(usize) -> usize) -> Option<Vec<Range<usize>>> {
    let mut result = Vec::new();
    let mut position = value.iter().position(|&byte| byte == b'%')?;
    while position < value.len() {
        if value[position] != b'%' {
            position += 1;
            continue;
        }
        let start = position;
        position += 1;
        while value
            .get(position)
            .is_some_and(|byte| b"#0+- ".contains(byte))
        {
            position += 1;
        }
        let mut pending_index = index(value, &mut position)?;
        size(value, &mut position, &mut pending_index);
        if value.get(position) == Some(&b'.') {
            position += 1;
            pending_index |= index(value, &mut position)?;
            size(value, &mut position, &mut pending_index);
        }
        if !pending_index {
            index(value, &mut position)?;
        }
        let verb = *value.get(position)?;
        position += rune_len(&value[position..]);
        if verb != b'%' {
            result.push(offset(start)..offset(position));
        }
    }
    Some(result)
}

fn index(value: &[u8], position: &mut usize) -> Option<bool> {
    if value.get(*position) != Some(&b'[') {
        return Some(false);
    }
    *position += 1;
    let start = *position;
    let mut number = 0_u32;
    while let Some(digit) = value.get(*position).filter(|byte| byte.is_ascii_digit()) {
        number = number
            .checked_mul(10)?
            .checked_add(u32::from(*digit - b'0'))?;
        if number > i32::MAX as u32 {
            return None;
        }
        *position += 1;
    }
    if *position == start || number == 0 || value.get(*position) != Some(&b']') {
        return None;
    }
    *position += 1;
    Some(true)
}

fn size(value: &[u8], position: &mut usize, pending_index: &mut bool) {
    if value.get(*position) == Some(&b'*') {
        *position += 1;
        *pending_index = false;
    } else {
        // Width and precision overflow is accepted by the reference parser.
        while value.get(*position).is_some_and(u8::is_ascii_digit) {
            *position += 1;
        }
    }
}

fn rune_len(value: &[u8]) -> usize {
    let width = match value[0] {
        0xc2..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf4 => 4,
        _ => return 1,
    };
    // Go's UTF-8 decoder consumes one byte for each malformed encoding.
    value
        .get(..width)
        .filter(|bytes| std::str::from_utf8(bytes).is_ok())
        .map_or(1, |_| width)
}

struct Character {
    value: char,
    source_len: usize,
    byte: Option<u8>,
}

fn unquote(body: &str, quote: u8) -> Option<Vec<u8>> {
    if quote == b'`' {
        return (!body.contains('`')).then(|| body.bytes().filter(|byte| *byte != b'\r').collect());
    }
    let mut value = Vec::with_capacity(body.len());
    let mut rest = body;
    while !rest.is_empty() {
        let character = character(rest, quote)?;
        if let Some(byte) = character.byte {
            value.push(byte);
        } else {
            let mut encoded = [0; 4];
            value.extend_from_slice(character.value.encode_utf8(&mut encoded).as_bytes());
        }
        rest = &rest[character.source_len..];
    }
    Some(value)
}

fn character(source: &str, quote: u8) -> Option<Character> {
    let bytes = source.as_bytes();
    let first = *bytes.first()?;
    if first == quote && quote == b'"' {
        return None;
    }
    if first != b'\\' {
        let value = source.chars().next()?;
        return Some(Character {
            value,
            source_len: value.len_utf8(),
            byte: None,
        });
    }
    let escaped = *bytes.get(1)?;
    let (value, source_len, byte) = match escaped {
        b'a' => ('\u{7}', 2, None),
        b'b' => ('\u{8}', 2, None),
        b'f' => ('\u{c}', 2, None),
        b'n' => ('\n', 2, None),
        b'r' => ('\r', 2, None),
        b't' => ('\t', 2, None),
        b'v' => ('\u{b}', 2, None),
        b'\\' => ('\\', 2, None),
        b'"' if quote == b'"' => ('"', 2, None),
        b'x' => {
            let byte = u8::try_from(digits(bytes.get(2..)?, 2, 16)?).ok()?;
            (char::from(byte), 4, Some(byte))
        }
        b'u' | b'U' => {
            let count = if escaped == b'u' { 4 } else { 8 };
            let value = char::from_u32(digits(bytes.get(2..)?, count, 16)?)?;
            (value, count + 2, None)
        }
        b'0'..=b'7' => {
            let byte = u8::try_from(digits(bytes.get(1..)?, 3, 8)?).ok()?;
            (char::from(byte), 4, Some(byte))
        }
        _ => return None,
    };
    Some(Character {
        value,
        source_len,
        byte,
    })
}

fn digits(source: &[u8], count: usize, radix: u32) -> Option<u32> {
    source.get(..count)?.iter().try_fold(0_u32, |value, byte| {
        value
            .checked_mul(radix)?
            .checked_add(char::from(*byte).to_digit(radix)?)
    })
}

// Operations request endpoints in order, so even escaped literals only need
// the current rune's source span to map a decoded byte position.
fn source_offsets(mut rest: &str, quote: u8) -> impl FnMut(usize) -> usize {
    let mut source = 1;
    let mut previous = source;
    let mut logical = 0;
    move |position| {
        while logical < position && !rest.is_empty() {
            // The reference counts byte escapes as UTF-8 runes and also calls
            // UnquoteChar on raw strings. Errors consume the rest as a zero rune.
            let (length, width) = character(rest, quote)
                .map_or((rest.len(), 1), |ch| (ch.source_len, ch.value.len_utf8()));
            previous = source;
            source += length;
            logical += width;
            rest = &rest[length..];
        }
        if logical > position { previous } else { source }
    }
}

#[cfg(test)]
mod tests {
    use super::ranges;

    fn substrings(literal: &str) -> Option<Vec<&str>> {
        ranges(literal).map(|ranges| ranges.into_iter().map(|range| &literal[range]).collect())
    }

    #[test]
    fn handles_indexed_sizes_and_arbitrary_unicode_verbs() {
        let literal = r#""%[3]*.[2]*[1]f|%+08.2f|%[2]d|%🦀""#;
        assert_eq!(
            substrings(literal),
            Some(vec!["%[3]*.[2]*[1]f", "%+08.2f", "%[2]d", "%🦀"])
        );
    }

    #[test]
    fn maps_escaped_percent_and_unicode_prefixes_to_source_bytes() {
        let literal = r#""😀 \x25[2]d \u0025s \U00000025v \045q""#;
        assert_eq!(
            substrings(literal),
            Some(vec![r"\x25[2]d", r"\u0025s", r"\U00000025v", r"\045q"])
        );
    }

    #[test]
    fn adjacent_verbs_share_endpoints_in_plain_and_escaped_literals() {
        assert_eq!(substrings(r#""🙂%s%d%v""#), Some(vec!["%s", "%d", "%v"]));
        assert_eq!(
            substrings(r#""🙂%s\x25d%v""#),
            Some(vec!["%s", r"\x25d", "%v"])
        );
    }

    #[test]
    fn leaves_every_percent_verb_plain() {
        assert_eq!(substrings(r#""%#05% %% %s""#), Some(vec!["%s"]));
        assert_eq!(ranges(r#""%%""#), Some(Vec::new()));
    }

    #[test]
    fn accepts_empty_precision_and_overflowing_fixed_sizes() {
        let literal = r#""%.f %999999999999999999999d %[2]3d %[2].[3]*[1]d""#;
        assert_eq!(
            substrings(literal),
            Some(vec![
                "%.f",
                "%999999999999999999999d",
                "%[2]3d",
                "%[2].[3]*[1]d"
            ])
        );
    }

    #[test]
    fn rejects_the_entire_format_on_malformed_or_out_of_range_indexes() {
        for literal in [
            r#""%""#,
            r#""%12""#,
            r#""%[]d""#,
            r#""%[0]d""#,
            r#""%[-1]d""#,
            r#""%[2147483648]d""#,
            r#""%.[x]d""#,
            r#""%[2""#,
            r#""%s %[]d""#,
        ] {
            assert_eq!(ranges(literal), None, "{literal}");
        }
    }

    #[test]
    fn rejects_invalid_literals_multiline_literals_and_plain_text() {
        for literal in [
            "",
            "\"",
            "'%d'",
            "\"ordinary\"",
            "`\\x25d`",
            "`%d\n%s`",
            r#""\q%d""#,
            r#""\uD800%d""#,
            r#""\U00110000%d""#,
            r#""\400%d""#,
            r#""\xZ0%d""#,
            r#""%d"junk""#,
            "\"%d\n%s\"",
        ] {
            assert_eq!(ranges(literal), None, "{literal:?}");
        }
    }

    #[test]
    fn preserves_the_reference_byte_escape_position_mapping() {
        assert_eq!(ranges(r#""\xff%d""#), Some(std::iter::once(1..6).collect()));
    }

    #[test]
    fn preserves_the_reference_raw_string_position_mapping() {
        assert_eq!(ranges(r#"`\n%d`"#), Some(std::iter::once(4..5).collect()));
        assert_eq!(ranges(r#"`\q%d`"#), Some(std::iter::once(5..5).collect()));
    }
}
