//! Convert native constant keys to semantic field identity, without formatting paths.

use super::values::FieldKey;

/// Normalize only literal indices. Computed expressions never acquire a field
/// identity just because their source text matches a string or a number.
pub(super) fn literal(text: &str) -> Option<FieldKey<'_>> {
    Some(match text.as_bytes()[0] {
        b'\'' | b'"' => FieldKey::String(quoted(text)?.into()),
        b'[' => {
            let width = text.bytes().skip(1).take_while(|&b| b == b'=').count() + 2;
            let end = text.len().checked_sub(width)?;
            let body = text.get(width..end)?;
            let closing = &text.as_bytes()[end..];
            if closing[0] != b']'
                || closing[width - 1] != b']'
                || closing[1..width - 1] != text.as_bytes()[1..width - 1]
            {
                return None;
            }
            let mut bytes = body.bytes().peekable();
            let mut key = Vec::with_capacity(body.len());
            let mut first = true;
            while let Some(b) = bytes.next() {
                if matches!(b, b'\r' | b'\n') {
                    skip_pair(b, &mut bytes);
                    if !first {
                        key.push(b'\n');
                    }
                } else {
                    key.push(b);
                }
                first = false;
            }
            FieldKey::String(key.into())
        }
        _ => FieldKey::Number(number(text)),
    })
}

fn skip_pair(first: u8, bytes: &mut std::iter::Peekable<std::str::Bytes<'_>>) {
    bytes.next_if_eq(&if first == b'\n' { b'\r' } else { b'\n' });
}

// Lua strings contain bytes. Decimal and hexadecimal escapes produce one
// byte each, while a Unicode escape contributes its UTF-8 encoding.
fn quoted(text: &str) -> Option<Vec<u8>> {
    let mut bytes = text.bytes().peekable();
    let delimiter = bytes.next()?;
    let mut result = Vec::with_capacity(text.len().saturating_sub(2));
    while let Some(b) = bytes.next() {
        if b == delimiter {
            return Some(result);
        }
        if b != b'\\' {
            result.push(b);
            continue;
        }
        let escaped = bytes.next()?;
        let byte = match escaped {
            b'a' => 7,
            b'b' => 8,
            b'f' => 12,
            b'n' => b'\n',
            b'r' => b'\r',
            b't' => b'\t',
            b'v' => 11,
            b'\\' | b'"' | b'\'' => escaped,
            b'\n' | b'\r' => {
                skip_pair(escaped, &mut bytes);
                b'\n'
            }
            b'z' => {
                while bytes
                    .next_if(|b| b.is_ascii_whitespace() || *b == 11)
                    .is_some()
                {}
                continue;
            }
            b'x' => {
                let high = char::from(bytes.next()?).to_digit(16)?;
                let low = char::from(bytes.next()?).to_digit(16)?;
                (high * 16 + low) as u8
            }
            b'u' if bytes.next()? == b'{' => {
                let mut value = 0u32;
                let mut digits = 0;
                loop {
                    let b = bytes.next()?;
                    if b == b'}' && digits > 0 {
                        break;
                    }
                    value = value
                        .checked_mul(16)?
                        .checked_add(char::from(b).to_digit(16)?)?;
                    digits += 1;
                }
                let ch = char::from_u32(value)?;
                result.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
                continue;
            }
            b'0'..=b'9' => {
                let mut value = escaped - b'0';
                for _ in 0..2 {
                    let Some(next) = bytes.next_if(u8::is_ascii_digit) else {
                        break;
                    };
                    value = value.checked_mul(10)?.checked_add(next - b'0')?;
                }
                value
            }
            _ => return None,
        };
        result.push(byte);
    }
    None
}

fn number(text: &str) -> String {
    if text.ends_with(['i', 'I']) {
        return "number".to_owned();
    }
    let normalized;
    let text = if text.contains('_') {
        normalized = text.replace('_', "");
        normalized.as_str()
    } else {
        text
    };
    let digits = text.trim_end_matches(['u', 'U', 'l', 'L']);
    let (digits, radix) = if let Some(hex) = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
    {
        (hex, 16)
    } else if let Some(binary) = digits
        .strip_prefix("0b")
        .or_else(|| digits.strip_prefix("0B"))
    {
        (binary, 2)
    } else {
        (digits, 10)
    };
    if let Ok(n) = i64::from_str_radix(digits, radix) {
        return n.to_string();
    }
    if let Ok(n) = u64::from_str_radix(digits, radix) {
        if text.contains(['u', 'U']) {
            return n.to_string();
        }
        if radix != 10 {
            return (n as i64).to_string();
        }
    }
    if radix == 10 {
        return digits.parse::<f64>().unwrap_or_default().to_string();
    }
    let (mantissa, exponent) = digits.split_once(['p', 'P']).unwrap_or((digits, "0"));
    let (whole, part) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let value = |s: &str| {
        s.chars()
            .filter_map(|ch| ch.to_digit(radix))
            .fold(0.0, |v, d| v * radix as f64 + d as f64)
    };
    let mantissa = value(whole) + value(part) * 16f64.powi(-(part.len() as i32));
    (mantissa * 2f64.powi(exponent.parse().unwrap_or_default())).to_string()
}
