use gosyn::token::{Keyword, Operator};
use lumink_core::{ByteRange, VscodeSyntaxBuilder};

use super::{LinePrefix, Scopes};

pub(super) fn identifier(name: &str) -> Scopes {
    match name {
        "true" | "false" => &["constant.language.boolean.go"],
        "nil" => &["constant.language.null.go"],
        "iota" => &["constant.language.iota.go"],
        "bool" => &["storage.type.boolean.go"],
        "byte" => &["storage.type.byte.go"],
        "error" => &["storage.type.error.go"],
        "rune" => &["storage.type.rune.go"],
        "string" => &["storage.type.string.go"],
        "uintptr" => &["storage.type.uintptr.go"],
        "any" => &["entity.name.type.any.go"],
        "comparable" => &["entity.name.type.comparable.go"],
        "complex64" | "complex128" | "float32" | "float64" | "int" | "int8" | "int16" | "int32"
        | "int64" | "uint" | "uint8" | "uint16" | "uint32" | "uint64" => {
            &["storage.type.numeric.go"]
        }
        _ => &["variable.other.go"],
    }
}

pub(super) fn callee(name: &str, before: &str) -> Scopes {
    if before.ends_with('.') {
        return &["entity.name.function.support.go"];
    }
    match name {
        "append" | "cap" | "clear" | "close" | "complex" | "copy" | "delete" | "imag" | "len"
        | "make" | "max" | "min" | "new" | "panic" | "print" | "println" | "real" | "recover" => {
            &["entity.name.function.support.builtin.go"]
        }
        _ => match identifier(name) {
            ["variable.other.go"] => &["entity.name.function.support.go"],
            scopes => scopes,
        },
    }
}

pub(super) fn label(source: &str, start: usize, end: usize, prefix: LinePrefix) -> Scopes {
    if prefix == LinePrefix::Other {
        return if source[end..].starts_with(':') {
            &["variable.other.property.go"]
        } else {
            identifier(&source[start..end])
        };
    }
    let line_end = source[end..]
        .find(['\r', '\n'])
        .map_or(source.len(), |offset| end + offset);
    let after = source[end..line_end].trim();
    if (prefix == LinePrefix::Empty && after == ":")
        || (prefix == LinePrefix::Branch
            && (after.is_empty() || (after.starts_with("//") || after.starts_with("/*"))))
    {
        &["variable.other.label.go"]
    } else if source[end..].starts_with(':') {
        &["variable.other.property.go"]
    } else {
        identifier(&source[start..end])
    }
}

pub(super) fn keyword(keyword: Keyword) -> Scopes {
    match keyword {
        Keyword::Package => &["keyword.package.go"],
        Keyword::Import => &["keyword.control.import.go"],
        Keyword::Chan => &["keyword.channel.go"],
        Keyword::Const => &["keyword.const.go"],
        Keyword::Var => &["keyword.var.go"],
        Keyword::Func => &["keyword.function.go"],
        Keyword::Interface => &["keyword.interface.go"],
        Keyword::Map => &["keyword.map.go"],
        Keyword::Struct => &["keyword.struct.go"],
        Keyword::Type => &["keyword.type.go"],
        _ => &["keyword.control.go"],
    }
}

pub(super) fn operator(operator: Operator, source: &str, start: usize, end: usize) -> Scopes {
    use Operator as O;
    match operator {
        O::ParenLeft => &["punctuation.definition.begin.bracket.round.go"],
        O::ParenRight => &["punctuation.definition.end.bracket.round.go"],
        O::BraceLeft => &["punctuation.definition.begin.bracket.curly.go"],
        O::BraceRight => &["punctuation.definition.end.bracket.curly.go"],
        O::BarackLeft => &["punctuation.definition.begin.bracket.square.go"],
        O::BarackRight => &["punctuation.definition.end.bracket.square.go"],
        O::Comma => &["punctuation.other.comma.go"],
        O::Colon => &["punctuation.other.colon.go"],
        O::Dot => &["punctuation.other.period.go"],
        O::SemiColon => &["punctuation.terminator.go"],
        O::DotDotDot => &["keyword.operator.ellipsis.go"],
        O::Arrow => &["keyword.operator.channel.go"],
        O::Inc => &["keyword.operator.increment.go"],
        O::Dec => &["keyword.operator.decrement.go"],
        O::Equal | O::NotEqual | O::Less | O::Greater | O::LessEqual | O::GreaterEqual => {
            &["keyword.operator.comparison.go"]
        }
        O::AndAnd | O::OrOr | O::Not => &["keyword.operator.logical.go"],
        O::Assign
        | O::Define
        | O::AddAssign
        | O::SubAssign
        | O::MulAssign
        | O::QuoAssign
        | O::RemAssign
        | O::AndAssign
        | O::OrAssign
        | O::XorAssign
        | O::ShlAssign
        | O::ShrAssign
        | O::AndNotAssign => &["keyword.operator.assignment.go"],
        O::Star | O::And if address(source, start, end) => &["keyword.operator.address.go"],
        O::Add | O::Sub | O::Star | O::Quo | O::Rem => &["keyword.operator.arithmetic.go"],
        _ => &["keyword.operator.arithmetic.bitwise.go"],
    }
}

fn address(source: &str, start: usize, end: usize) -> bool {
    let word = |ch: char| ch.is_alphanumeric() || ch == '_';
    let before = source[..start].chars().next_back();
    let after = &source[end..];
    !before.is_some_and(word)
        && (after.chars().next().is_some_and(word)
            || after.starts_with(['[', ']'])
            || after.starts_with("<-"))
}

pub(super) fn comment(builder: &mut VscodeSyntaxBuilder, start: u32, text: &str) {
    let end = start + text.len() as u32;
    let block = text.starts_with("/*");
    builder.push_layer(
        ByteRange { start, end },
        if block {
            &["comment.block.go"]
        } else {
            &["comment.line.double-slash.go"]
        },
    );
    builder.push_layer(
        ByteRange {
            start,
            end: start + 2,
        },
        &["punctuation.definition.comment.go"],
    );
    if block {
        builder.push_layer(
            ByteRange {
                start: end - 2,
                end,
            },
            &["punctuation.definition.comment.go"],
        );
    }
}

pub(super) fn string(builder: &mut VscodeSyntaxBuilder, start: u32, text: &str, import: bool) {
    let end = start + text.len() as u32;
    let quote = text.as_bytes()[0];
    builder.push_layer(
        ByteRange { start, end },
        match quote {
            b'`' => &["string.quoted.raw.go"],
            b'\'' => &["string.quoted.rune.go"],
            _ => &["string.quoted.double.go"],
        },
    );
    builder.push_layer(
        ByteRange {
            start,
            end: start + 1,
        },
        &["punctuation.definition.string.begin.go"],
    );
    if import && quote == b'"' {
        builder.push_layer((start + 1..end - 1).into(), &["entity.name.import.go"]);
    } else if quote == b'\'' {
        builder.push_layer((start + 1..end - 1).into(), &["constant.other.rune.go"]);
    } else {
        string_contents(builder, start, text.as_bytes(), quote);
    }
    builder.push_layer(
        ByteRange {
            start: end - 1,
            end,
        },
        &["punctuation.definition.string.end.go"],
    );
}

fn string_contents(builder: &mut VscodeSyntaxBuilder, start: u32, bytes: &[u8], quote: u8) {
    let mut cursor = 1;
    while cursor + 1 < bytes.len() {
        let (length, scopes) = if quote != b'`' && bytes[cursor] == b'\\' {
            let length = match bytes[cursor + 1] {
                b'x' => 4,
                b'u' => 6,
                b'U' => 10,
                b'0'..=b'7' => 4,
                _ => 2,
            };
            (length, &["constant.character.escape.go"][..])
        } else if bytes[cursor] == b'%' {
            let Some(length) = placeholder(&bytes[cursor..bytes.len() - 1]) else {
                cursor += 1;
                continue;
            };
            (length, &["constant.other.placeholder.go"][..])
        } else {
            cursor += 1;
            continue;
        };
        builder.push_layer(
            (start + cursor as u32..start + (cursor + length) as u32).into(),
            scopes,
        );
        cursor += length;
    }
}

// TextMate accepts the spelling of placeholders even outside formatting calls.
// Walk the small format syntax directly rather than decoding string contents.
fn placeholder(bytes: &[u8]) -> Option<usize> {
    let mut cursor = 1;
    index(bytes, &mut cursor);
    for _ in 0..2 {
        if bytes
            .get(cursor)
            .is_some_and(|byte| b"+#-0 ".contains(byte))
        {
            cursor += 1;
        }
    }
    width(bytes, &mut cursor);
    if bytes.get(cursor) == Some(&b'.') {
        cursor += 1;
    }
    width(bytes, &mut cursor);
    if index(bytes, &mut cursor) && bytes.get(cursor) == Some(&b'*') {
        cursor += 1;
    }
    index(bytes, &mut cursor);
    bytes
        .get(cursor)
        .is_some_and(|byte| b"vT%tbcdoqxXUbeEfFgGspw".contains(byte))
        .then_some(cursor + 1)
}

fn width(bytes: &[u8], cursor: &mut usize) {
    if bytes.get(*cursor) == Some(&b'*') {
        *cursor += 1;
    } else {
        while bytes.get(*cursor).is_some_and(u8::is_ascii_digit) {
            *cursor += 1;
        }
    }
}

fn index(bytes: &[u8], cursor: &mut usize) -> bool {
    if bytes.get(*cursor) != Some(&b'[') {
        return false;
    }
    let mut end = *cursor + 1;
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    if end > *cursor + 1 && bytes.get(end) == Some(&b']') {
        *cursor = end + 1;
        true
    } else {
        false
    }
}

pub(super) fn number(builder: &mut VscodeSyntaxBuilder, start: u32, text: &str) {
    let bytes = text.as_bytes();
    let (mut cursor, digits, prefix, exponent) = match bytes.get(..2) {
        Some(b"0x" | b"0X") => (
            2,
            &["constant.numeric.hexadecimal.go"][..],
            &["keyword.other.unit.hexadecimal.go"][..],
            b'p',
        ),
        Some(b"0b" | b"0B") => (
            2,
            &["constant.numeric.binary.go"][..],
            &["keyword.other.unit.binary.go"][..],
            0,
        ),
        Some(b"0o" | b"0O") => (
            2,
            &["constant.numeric.octal.go"][..],
            &["keyword.other.unit.octal.go"][..],
            0,
        ),
        _ => (0, &["constant.numeric.decimal.go"][..], &[][..], b'e'),
    };
    if cursor != 0 {
        builder.push_layer(
            ByteRange {
                start,
                end: start + cursor as u32,
            },
            prefix,
        );
        if bytes.get(cursor) == Some(&b'_') {
            cursor += 1;
        }
    }
    let mut exponent_digits = false;
    while cursor < bytes.len() {
        let from = cursor;
        let scopes = if bytes[cursor] == b'i' {
            cursor += 1;
            &["keyword.other.unit.imaginary.go"][..]
        } else if exponent != 0 && bytes[cursor].to_ascii_lowercase() == exponent {
            cursor += 1;
            exponent_digits = true;
            if exponent == b'p' {
                &["keyword.other.unit.exponent.hexadecimal.go"][..]
            } else {
                &["keyword.other.unit.exponent.decimal.go"][..]
            }
        } else if bytes[cursor] == b'+' || bytes[cursor] == b'-' {
            cursor += 1;
            match (exponent, bytes[from]) {
                (b'p', b'+') => &["keyword.operator.plus.exponent.hexadecimal.go"][..],
                (b'p', _) => &["keyword.operator.minus.exponent.hexadecimal.go"][..],
                (_, b'+') => &["keyword.operator.plus.exponent.decimal.go"][..],
                _ => &["keyword.operator.minus.exponent.decimal.go"][..],
            }
        } else if bytes[cursor] == b'.' {
            cursor += 1;
            if from == 0 {
                &["punctuation.other.period.go"][..]
            } else if exponent == b'p' {
                digits
            } else {
                &["constant.numeric.decimal.point.go"][..]
            }
        } else {
            while cursor < bytes.len()
                && bytes[cursor] != b'i'
                && bytes[cursor] != b'.'
                && bytes[cursor] != b'+'
                && bytes[cursor] != b'-'
                && (exponent == 0 || bytes[cursor].to_ascii_lowercase() != exponent)
            {
                cursor += 1;
            }
            if exponent_digits {
                if exponent == b'p' {
                    &["constant.numeric.exponent.hexadecimal.go"][..]
                } else {
                    &["constant.numeric.exponent.decimal.go"][..]
                }
            } else {
                digits
            }
        };
        builder.push_layer((start + from as u32..start + cursor as u32).into(), scopes);
        for (offset, &byte) in bytes[from..cursor].iter().enumerate() {
            if byte == b'_' {
                let position = start + (from + offset) as u32;
                builder.push_layer(
                    (position..position + 1).into(),
                    &["punctuation.separator.constant.numeric.go"],
                );
            }
        }
    }
}
