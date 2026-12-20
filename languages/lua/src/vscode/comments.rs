use emmylua_parser::LuaSyntaxKind as N;
use lumink_core::ByteRange;

use super::{Builder, Scopes, scopes};

pub(super) fn collect(plan: &mut Builder, range: ByteRange, tags: &[(ByteRange, N)], source: &str) {
    let bytes = source.as_bytes();
    let mut cursor = range.start as usize;
    let limit = range.end as usize;
    let mut tag_index = 0;
    while cursor < limit {
        if bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
            continue;
        }
        if !bytes[cursor..].starts_with(b"--") {
            break;
        }
        let start = cursor;
        let leading = source[..start].trim_end_matches([' ', '\t']).len();
        if leading == 0 || matches!(bytes.get(leading - 1), Some(b'\r' | b'\n')) {
            plan.push_layer(
                (leading as u32..start as u32).into(),
                scopes!("punctuation.whitespace.comment.leading.lua"),
            );
        }
        cursor += 2;
        let mut opening = cursor;
        if bytes.get(opening) == Some(&b'[') {
            opening += 1;
            while bytes.get(opening) == Some(&b'=') {
                opening += 1;
            }
        }
        if opening > cursor && bytes.get(opening) == Some(&b'[') {
            let delimiter = &source[cursor..=opening];
            let closing = delimiter.replace('[', "]");
            let content = opening + 1;
            let close = source[content..limit]
                .find(&closing)
                .map(|offset| content + offset);
            cursor = close.map_or(limit, |close| close + closing.len());
            plan.push_layer(
                (start as u32..cursor as u32).into(),
                scopes!("comment.block.lua"),
            );
            plan.push_layer(
                (start as u32..content as u32).into(),
                scopes!("punctuation.definition.comment.begin.lua"),
            );
            if let Some(close) = close {
                let close = if close >= content + 2 && bytes[close - 2..close] == *b"--" {
                    close - 2
                } else {
                    close
                };
                plan.push_layer(
                    (close as u32..cursor as u32).into(),
                    scopes!("punctuation.definition.comment.end.lua"),
                );
            }
            continue;
        }
        while cursor < limit && !matches!(bytes[cursor], b'\r' | b'\n') {
            cursor += 1;
        }
        let text = &source[start..cursor];
        let (opening, scopes): (usize, Scopes) = if text.starts_with("----") {
            (4, scopes!("comment.line.double-dash.lua"))
        } else if text.starts_with("---") {
            (3, scopes!("comment.line.double-dash.documentation.lua"))
        } else {
            (2, scopes!("comment.line.double-dash.lua"))
        };
        plan.push_layer((start as u32..cursor as u32).into(), scopes);
        plan.push_layer(
            (start as u32..(start + opening) as u32).into(),
            scopes!("punctuation.definition.comment.lua"),
        );
        if opening == 3 {
            while tags
                .get(tag_index)
                .is_some_and(|(range, _)| range.end <= (start + 3) as u32)
            {
                tag_index += 1;
            }
            if let Some((_, kind)) = tags
                .get(tag_index)
                .filter(|(range, _)| range.start < cursor as u32)
            {
                documentation(plan, *kind, source, start + 3, cursor);
            }
        }
    }
}

pub(super) fn annotation(kind: N) -> bool {
    matches!(
        kind,
        N::DocTagClass
            | N::DocTagField
            | N::DocTagParam
            | N::DocTagReturn
            | N::DocTagType
            | N::DocTagGeneric
            | N::DocTagAlias
            | N::DocTagEnum
            | N::DocTagSee
            | N::DocTagDeprecated
            | N::DocTagNodiscard
            | N::DocTagAsync
            | N::DocTagOverload
            | N::DocTagCast
            | N::DocTagModule
            | N::DocTagOperator
            | N::DocTagDiagnostic
            | N::DocTagVersion
            | N::DocTagMeta
    )
}

fn documentation(plan: &mut Builder, kind: N, source: &str, start: usize, end: usize) {
    // The recovering documentation CST identifies supported annotation kinds.
    // A line's remaining words are projected within that known tag, including
    // descriptive names which the editor grammar intentionally treats as types.
    let bytes = source.as_bytes();
    let mut cursor = start;
    while cursor < end && matches!(bytes[cursor], b' ' | b'\t') {
        cursor += 1;
    }
    if bytes.get(cursor) != Some(&b'@') {
        return;
    }
    cursor += 1;
    while cursor < end && (bytes[cursor].is_ascii_alphabetic() || bytes[cursor] == b'-') {
        cursor += 1;
    }
    plan.push_layer(
        (start as u32..cursor as u32).into(),
        scopes!("storage.type.annotation.lua"),
    );
    if matches!(
        kind,
        N::DocTagDeprecated | N::DocTagNodiscard | N::DocTagAsync | N::DocTagMeta
    ) {
        return;
    }
    let mut first = true;
    let mut type_word = false;
    let mut function_type = false;
    while cursor < end {
        let begin = cursor;
        match bytes[cursor] {
            b'#' | b'@' => break,
            b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'*' | b'0'..=b'9' | b'.' => {
                cursor += 1;
                while cursor < end
                    && (bytes[cursor].is_ascii_alphanumeric()
                        || matches!(
                            bytes[cursor],
                            b'_' | b'.' | b'*' | b'-' | b'[' | b']' | b'<' | b'>'
                        ))
                {
                    cursor += 1;
                }
                let word = &source[begin..cursor];
                let is_function = word == "fun" && !type_word;
                let parameter = function_type
                    && word
                        .as_bytes()
                        .first()
                        .is_some_and(|byte| byte.is_ascii_alphabetic() || *byte == b'_')
                    && source[cursor..end]
                        .trim_start_matches([' ', '\t'])
                        .trim_start_matches('?')
                        .starts_with(':');
                let scopes: Scopes = match kind {
                    N::DocTagClass | N::DocTagSee | N::DocTagVersion => {
                        scopes!("support.class.lua")
                    }
                    N::DocTagGeneric if first => scopes!("storage.type.generic.lua"),
                    N::DocTagAlias | N::DocTagEnum if first => scopes!("variable.lua"),
                    N::DocTagParam | N::DocTagField if first => {
                        scopes!("entity.name.variable.lua")
                    }
                    N::DocTagCast if first => scopes!("variable.other.lua"),
                    N::DocTagDiagnostic if first => scopes!("keyword.other.unit"),
                    N::DocTagDiagnostic => scopes!("support.class.lua"),
                    N::DocTagOperator if first => scopes!("support.function.library.lua"),
                    _ if is_function => scopes!("keyword.control.lua"),
                    _ if parameter => scopes!("entity.name.variable.lua"),
                    _ if word == "async" => scopes!("entity.name.tag.lua"),
                    _ => scopes!("support.type.lua"),
                };
                if scopes == scopes!("support.type.lua") {
                    while cursor < end && matches!(bytes[cursor], b' ' | b'\t') {
                        cursor += 1;
                    }
                }
                plan.push_layer((begin as u32..cursor as u32).into(), scopes);
                type_word = scopes == scopes!("support.type.lua");
                function_type |= scopes == scopes!("keyword.control.lua");
                first = false;
            }
            b'\'' | b'"' => {
                let quote = bytes[cursor];
                cursor += 1;
                while cursor < end && bytes[cursor] != quote {
                    cursor += 1 + usize::from(bytes[cursor] == b'\\' && cursor + 1 < end);
                }
                cursor += usize::from(cursor < end);
                super::lexical::string(plan, source, (begin as u32..cursor as u32).into(), false);
                first = false;
            }
            b'`' if type_word => {
                super::lexical::string(plan, source, (begin as u32..end as u32).into(), false);
                break;
            }
            b'[' if kind == N::DocTagField && first => {
                cursor += 1;
                plan.push_layer(
                    (begin as u32..cursor as u32).into(),
                    scopes!("keyword.operator.lua"),
                );
                first = false;
            }
            b'(' | b')' if !function_type => {
                cursor += 1;
                if bytes[begin] == b')' {
                    type_word = false;
                }
            }
            b':' | b',' | b'?' | b'|' | b'{' | b'}' | b'`' | b'(' | b')' | b'<' | b'>' | b'['
            | b']' => {
                cursor += 1;
                let scopes: Scopes = if kind == N::DocTagDiagnostic && bytes[begin] == b':' {
                    scopes!("keyword.operator.unit")
                } else {
                    scopes!("keyword.operator.lua")
                };
                let optional_return =
                    kind == N::DocTagReturn && !function_type && bytes[begin] == b'?';
                if !optional_return
                    && !matches!(
                        kind,
                        N::DocTagClass
                            | N::DocTagSee
                            | N::DocTagGeneric
                            | N::DocTagDiagnostic
                            | N::DocTagVersion
                    )
                {
                    while cursor < end && matches!(bytes[cursor], b' ' | b'\t') {
                        cursor += 1;
                    }
                }
                plan.push_layer((begin as u32..cursor as u32).into(), scopes);
                type_word = false;
            }
            _ => cursor += 1,
        }
    }
}
