//! Token-local scopes inside the enclosing YAML regions.
use super::{Context, indices, line_breaks, structure::Scopes, tag};
use crate::token::{Kind, plain_scalar, quote_escapes};
use lumink_core::ByteRange;

// The grammar version only affects TextMate. Zed classifies plain scalars
// independently of the version directive.
fn literal(kind: Kind, token: &str, version: Option<tag::Version>) -> Option<Scopes> {
    let legacy = version == Some(tag::Version::V1_1);
    match kind {
        Kind::Boolean => return Some(&["constant.language.boolean.yaml"]),
        Kind::Null => return Some(&["constant.language.null.yaml"]),
        Kind::String | Kind::Key if legacy => {
            if matches!(
                token,
                "y" | "Y"
                    | "n"
                    | "N"
                    | "yes"
                    | "Yes"
                    | "YES"
                    | "no"
                    | "No"
                    | "NO"
                    | "on"
                    | "On"
                    | "ON"
                    | "off"
                    | "Off"
                    | "OFF"
            ) {
                return Some(&["constant.language.boolean.yaml"]);
            }
        }
        Kind::Number => {}
        _ => return None,
    }
    let unsigned = token.strip_prefix(['+', '-']).unwrap_or(token);
    if matches!(unsigned, ".inf" | ".Inf" | ".INF") {
        return Some(&["constant.numeric.float.inf.yaml"]);
    }
    if matches!(token, ".nan" | ".NaN" | ".NAN") {
        return Some(&["constant.numeric.float.nan.yaml"]);
    }
    if legacy {
        return legacy_number(unsigned);
    }
    Some(if token.starts_with("0x") {
        &["constant.numeric.integer.hexadecimal.yaml"]
    } else if token.starts_with("0o") {
        &["constant.numeric.integer.octal.yaml"]
    } else if token.contains(['.', 'e', 'E']) {
        &["constant.numeric.float.yaml"]
    } else {
        &["constant.numeric.integer.decimal.yaml"]
    })
}

fn legacy_number(unsigned: &str) -> Option<Scopes> {
    let digits =
        |text: &str, radix| !text.is_empty() && text.chars().all(|c| c == '_' || c.is_digit(radix));
    if let Some(hex) = unsigned.strip_prefix("0x") {
        return digits(hex, 16).then_some(&["constant.numeric.integer.hexadecimal.yaml"]);
    }
    if let Some(binary) = unsigned.strip_prefix("0b") {
        return digits(binary, 2).then_some(&["constant.numeric.integer.binary.yaml"]);
    }
    if let Some((integer, fraction)) = unsigned.split_once('.') {
        if !integer.is_empty() && (!integer.as_bytes()[0].is_ascii_digit() || !digits(integer, 10))
        {
            return None;
        }
        let (fraction, exponent) = fraction
            .split_once(['e', 'E'])
            .map_or((fraction, None), |(mantissa, exp)| (mantissa, Some(exp)));
        if let Some(exp) = exponent {
            let digits = exp.strip_prefix(['+', '-'])?;
            if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
        }
        return fraction
            .bytes()
            .all(|b| b.is_ascii_digit())
            .then_some(&["constant.numeric.float.decimal.yaml"]);
    }
    if unsigned != "0"
        && let Some(octal) = unsigned.strip_prefix('0')
    {
        return digits(octal, 8).then_some(&["constant.numeric.integer.octal.yaml"]);
    }
    (unsigned.as_bytes().first().is_some_and(u8::is_ascii_digit) && digits(unsigned, 10))
        .then_some(&["constant.numeric.integer.decimal.yaml"])
}

fn plain_scopes(key: bool, flow: bool) -> Scopes {
    match (key, flow) {
        (true, true) => &[
            "meta.flow.map.key.yaml",
            "string.unquoted.plain.in.yaml",
            "entity.name.tag.yaml",
        ],
        (true, false) => &[
            "meta.map.key.yaml",
            "string.unquoted.plain.yaml",
            "entity.name.tag.yaml",
        ],
        (false, true) => &["string.unquoted.plain.in.yaml"],
        (false, false) => &["string.unquoted.plain.out.yaml"],
    }
}

fn token_scopes(kind: Kind, token: &str, context: Context) -> Scopes {
    match kind {
        Kind::Key if token.starts_with('"') => &[
            "meta.map.key.yaml",
            "string.quoted.double.yaml",
            "entity.name.tag.yaml",
        ],
        Kind::Key if token.starts_with('\'') => &[
            "meta.map.key.yaml",
            "string.quoted.single.yaml",
            "entity.name.tag.yaml",
        ],
        Kind::Key => plain_scopes(true, context.flow),
        Kind::String if token.starts_with('"') => &["string.quoted.double.yaml"],
        Kind::String if token.starts_with('\'') => &["string.quoted.single.yaml"],
        Kind::String => plain_scopes(false, context.flow),
        Kind::Boolean | Kind::Null | Kind::Number => plain_scopes(context.is_key, context.flow),
        Kind::BlockString => &["string.unquoted.block.yaml"],
        Kind::Comment => &["comment.line.number-sign.yaml"],
        Kind::Anchor => &["keyword.control.flow.anchor.yaml"],
        Kind::Alias => &["keyword.control.flow.alias.yaml"],
        Kind::Tag => &["storage.type.tag.yaml"],
        Kind::Directive => &["meta.directive.yaml"],
        Kind::DocumentMarker if token == "..." => &["entity.other.document.end.yaml"],
        Kind::DocumentMarker => &["entity.other.document.begin.yaml"],
        Kind::BlockHeader if token.starts_with('>') => {
            &["keyword.control.flow.block-scalar.folded.yaml"]
        }
        Kind::BlockHeader => &["keyword.control.flow.block-scalar.literal.yaml"],
        Kind::Punctuation => match token {
            "?" => &["punctuation.definition.map.key.yaml"],
            "," if context.flow && context.mapping => &["punctuation.separator.mapping.yaml"],
            ":" => &["punctuation.separator.map.value.yaml"],
            "-" => &["punctuation.definition.block.sequence.item.yaml"],
            "[" => &["punctuation.definition.sequence.begin.yaml"],
            "]" => &["punctuation.definition.sequence.end.yaml"],
            "{" => &["punctuation.definition.mapping.begin.yaml"],
            "}" => &["punctuation.definition.mapping.end.yaml"],
            "," => &["punctuation.separator.sequence.yaml"],
            _ => &["punctuation.indicator.yaml"],
        },
    }
}

fn separators(token: &str, base: u32) -> impl Iterator<Item = ByteRange> + '_ {
    let double_quoted = token.starts_with('"');
    let mut start = 0;
    line_breaks(token)
        .chain([token.len()])
        .flat_map(move |end| {
            let line = &token[start..end];
            let offset = base + start as u32;
            start = end + 1;
            let leading = line.len() - line.trim_start_matches([' ', '\t']).len();
            let body = line.trim_end_matches([' ', '\t']);
            let mut trailing = body.len().max(leading);
            if double_quoted && trailing < line.len() {
                // An unpaired backslash consumes the first space or tab.
                let slashes = trailing - body.trim_end_matches('\\').len();
                trailing += slashes % 2;
            }
            [0..leading, trailing..line.len()]
                .into_iter()
                .filter(|r| !r.is_empty())
                .map(move |r| (offset + r.start as u32..offset + r.end as u32).into())
        })
}

fn scalar_lines(
    token: &str,
    base: u32,
    plain_value: bool,
    ctx: Context,
    mut push_layer: impl FnMut(ByteRange, Scopes),
) {
    const SPACE: Scopes = &["punctuation.whitespace.separator.yaml"];
    if plain_value {
        // TextMate can color a literal on just the opening line.
        let line = &token[..line_breaks(token).next().unwrap_or(token.len())];
        let first = line.trim_end_matches([' ', '\t']);
        if let Some(scopes) = literal(plain_scalar(first), first, ctx.version) {
            push_layer((base..base + first.len() as u32).into(), scopes);
        }
    }
    let mut spaces = separators(token, base).peekable();
    if ctx.has_escapes {
        quote_escapes(token, |start, end, scope| {
            let start = base + start as u32;
            while let Some(space) = spaces.next_if(|space| space.start < start) {
                push_layer(space, SPACE);
            }
            push_layer((start..base + end as u32).into(), scope);
        });
    }
    for space in spaces {
        push_layer(space, SPACE);
    }
}

pub(super) fn write(
    source: &str,
    kind: Kind,
    range: ByteRange,
    ctx: Context,
    mut push_layer: impl FnMut(ByteRange, Scopes),
) {
    let token = &source[indices(range)];
    if kind == Kind::BlockString {
        // The structural emitter splits block bodies by line.
        return;
    }
    {
        let mut emit = |start, end, scopes| {
            push_layer((range.start + start..range.start + end).into(), scopes);
        };
        if kind == Kind::Tag {
            tag::tag(token, ctx.version == Some(tag::Version::V1_0), &mut emit);
            return;
        }
        if kind == Kind::Directive {
            tag::directive(token, &mut emit);
            return;
        }
        if kind == Kind::Comment && ctx.is_key {
            let end = token.len() as u32;
            let text_end = token.trim_end_matches([' ', '\t']).len() as u32;
            emit(0, end, token_scopes(Kind::Key, token, ctx));
            if text_end < end {
                emit(text_end, end, &["punctuation.whitespace.separator.yaml"]);
            }
            return;
        }
        if kind == Kind::Comment
            && let Some(word) = ctx.reserved_word
        {
            // The reserved directive grammar consumes all remaining
            // words on this line, including a parser's comment token.
            tag::reserved_words(token, 0, word, &mut emit);
            return;
        }
    }
    let scopes = token_scopes(kind, token, ctx);
    let begin = ByteRange {
        start: range.start,
        end: range.start + 1,
    };
    let layer_range = if kind == Kind::BlockHeader {
        begin
    } else {
        range
    };
    push_layer(layer_range, scopes);
    if let Some(literal) = literal(kind, token, ctx.version) {
        push_layer(range, literal);
        return;
    }
    if matches!(kind, Kind::Key | Kind::String) && token.starts_with(['"', '\'']) {
        push_layer(begin, &["punctuation.definition.string.begin.yaml"]);
        if kind == Kind::String && ctx.multiline {
            scalar_lines(token, range.start, false, ctx, &mut push_layer);
        } else if ctx.has_escapes {
            quote_escapes(token, |start, end, scope| {
                push_layer(
                    (range.start + start as u32..range.start + end as u32).into(),
                    scope,
                );
            });
        }
        if token.len() > 1 && token.as_bytes().first() == token.as_bytes().last() {
            push_layer(
                (range.end - 1..range.end).into(),
                &["punctuation.definition.string.end.yaml"],
            );
        }
    } else if ctx.multiline && (kind == Kind::String || kind == Kind::Key && !ctx.flow) {
        scalar_lines(
            token,
            range.start,
            kind == Kind::String,
            ctx,
            &mut push_layer,
        );
    } else if kind == Kind::Comment {
        push_layer(begin, &["punctuation.definition.comment.yaml"]);
    } else if kind == Kind::Anchor {
        push_layer(begin, &["punctuation.definition.anchor.yaml"]);
        push_layer(
            (range.start + 1..range.end).into(),
            &["variable.other.anchor.yaml"],
        );
    } else if kind == Kind::Alias {
        push_layer(begin, &["punctuation.definition.alias.yaml"]);
        push_layer(
            (range.start + 1..range.end).into(),
            &["variable.other.alias.yaml"],
        );
    } else if kind == Kind::BlockHeader {
        for (index, indicator) in token.bytes().enumerate().skip(1) {
            let offset = range.start + index as u32;
            match indicator {
                b'+' | b'-' => push_layer(
                    (offset..offset + 1).into(),
                    &["storage.modifier.chomping-indicator.yaml"],
                ),
                b'1'..=b'9' if index + 1 == token.len() => push_layer(
                    (offset..offset + 1).into(),
                    &["constant.numeric.indentation-indicator.yaml"],
                ),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::scalar_lines;

    #[test]
    fn multiline_literals_and_separators_keep_source_offsets() {
        let text = "true  \r\n  茶 \r\tlast";
        let mut spans = Vec::new();
        scalar_lines(text, 9, true, Default::default(), |range, _| {
            spans.push(&text[range.start as usize - 9..range.end as usize - 9]);
        });
        assert_eq!(spans, ["true", "  ", "  ", " ", "\t"]);
    }
}
