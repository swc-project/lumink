use lumink_core::ByteRange;

use super::{Builder, Scopes, scopes};

/// Each event already supplies a complete short or long comment. Check the
/// closing delimiter at the end instead of scanning the content again.
pub(super) fn single(plan: &mut Builder, range: ByteRange, source: &str, annotations: bool) {
    let text = &source[range.start as usize..range.end as usize];
    let start = range.start as usize;
    let limit = range.end as usize;
    let bytes = &source.as_bytes()[..limit];
    let leading = source[..start].trim_end_matches([' ', '\t']).len();
    if leading == 0 || matches!(bytes.get(leading - 1), Some(b'\r' | b'\n')) {
        plan.push_layer(
            (leading as u32..start as u32).into(),
            scopes!("punctuation.whitespace.comment.leading.lua"),
        );
    }
    let cursor = start + 2;
    let mut opening = cursor;
    if bytes.get(opening) == Some(&b'[') {
        opening += 1;
        while bytes.get(opening) == Some(&b'=') {
            opening += 1;
        }
    }
    if opening > cursor && bytes.get(opening) == Some(&b'[') {
        let content = opening + 1;
        let close = limit.checked_sub(content - cursor).filter(|&at| {
            at >= content
                && bytes[at] == b']'
                && bytes[limit - 1] == b']'
                && bytes[at + 1..limit - 1] == bytes[cursor + 1..opening]
        });
        plan.push_layer(range, scopes!("comment.block.lua"));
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
                (close as u32..limit as u32).into(),
                scopes!("punctuation.definition.comment.end.lua"),
            );
        }
        return;
    }
    let (opening, scopes): (usize, Scopes) = if text.starts_with("----") {
        (4, scopes!("comment.line.double-dash.lua"))
    } else if annotations && text.starts_with("---") {
        (3, scopes!("comment.line.double-dash.documentation.lua"))
    } else {
        (2, scopes!("comment.line.double-dash.lua"))
    };
    plan.push_layer(range, scopes);
    plan.push_layer(
        (start as u32..(start + opening) as u32).into(),
        scopes!("punctuation.definition.comment.lua"),
    );
    if opening == 3 {
        documentation(plan, source, start + 3, limit);
    }
}

// Tags with identical TextMate payload rules share a scanner state.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Tag {
    Marker,
    Class,
    Type,
    Param,
    Field,
    Return,
    Generic,
    Alias,
    Enum,
    Cast,
    Diagnostic,
    Operator,
    Version,
}

const WORD: [bool; 256] = {
    let mut chars = [false; 256];
    let mut i = 0;
    while i < chars.len() {
        let b = i as u8;
        chars[i] = b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'*' | b'-');
        i += 1;
    }
    chars
};

#[inline(never)]
fn ldoc(plan: &mut Builder, name: &str, tag: u32, end: u32) {
    if matches!(
        name,
        "annotation"
            | "author"
            | "charset"
            | "classmod"
            | "comment"
            | "constructor"
            | "copyright"
            | "description"
            | "example"
            | "export"
            | "factory"
            | "file"
            | "fixme"
            | "function"
            | "include"
            | "lfunction"
            | "license"
            | "local"
            | "name"
            | "pragma"
            | "raise"
            | "release"
            | "script"
            | "section"
            | "set"
            | "static"
            | "submodule"
            | "summary"
            | "tfield"
            | "thread"
            | "tparam"
            | "treturn"
            | "todo"
            | "topic"
            | "usage"
            | "warning"
            | "within"
    ) {
        plan.push_layer(
            (tag - 1..tag).into(),
            scopes!("punctuation.definition.block.tag.ldoc"),
        );
        plan.push_layer((tag..end).into(), scopes!("storage.type.class.ldoc"));
    }
}

fn documentation(plan: &mut Builder, source: &str, start: usize, end: usize) {
    // A line's remaining words are projected within that known tag, including
    // descriptive names which the editor grammar intentionally treats as types.
    // Quoted Lua tokens may absorb trailing horizontal whitespace. Keep
    // that scan inside the parent comment, which can end before the spaces.
    let source = &source[..end];
    let bytes = source.as_bytes();
    if bytes.get(start) == Some(&b'|') {
        return alternative(plan, source, start);
    }
    let mut cursor = start;
    while cursor < end && matches!(bytes[cursor], b' ' | b'\t') {
        cursor += 1;
    }
    if bytes.get(cursor) != Some(&b'@') {
        return;
    }
    cursor += 1;
    let tag = cursor;
    while cursor < end && (bytes[cursor].is_ascii_alphanumeric() || bytes[cursor] == b'_') {
        cursor += 1;
    }
    let kind = match &source[tag..cursor] {
        "interface" | "class" | "see" => Tag::Class,
        "type" | "overload" | "module" | "vararg" => Tag::Type,
        "param" => Tag::Param,
        "field" => Tag::Field,
        "return" => Tag::Return,
        "generic" => Tag::Generic,
        "alias" => Tag::Alias,
        "enum" => Tag::Enum,
        "cast" => Tag::Cast,
        "diagnostic" => Tag::Diagnostic,
        "operator" => Tag::Operator,
        "version" => Tag::Version,
        "deprecated" | "nodiscard" | "async" | "meta" | "private" | "protected" | "package" => {
            Tag::Marker
        }
        name => return ldoc(plan, name, tag as u32, cursor as u32),
    };
    plan.push_layer(
        (start as u32..cursor as u32).into(),
        scopes!("storage.type.annotation.lua"),
    );
    if kind == Tag::Marker {
        return;
    }
    let mut first = true;
    let mut type_word = false;
    let mut function_type = false;
    while cursor < end {
        let begin = cursor;
        match bytes[cursor] {
            b'#' | b'@' => break,
            b'+' | b'-' if kind == Tag::Cast => {
                cursor += 1;
                plan.push_layer(
                    (begin as u32..cursor as u32).into(),
                    scopes!("keyword.operator.lua"),
                );
            }
            b'0'..=b'9' if !type_word && kind != Tag::Version => cursor += 1,
            b'-' if !type_word => cursor += 1,
            b'[' if function_type || kind == Tag::Field && first => {
                cursor += 1;
                plan.push_layer(
                    (begin as u32..cursor as u32).into(),
                    scopes!("keyword.operator.lua"),
                );
                first = false;
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'*' | b'0'..=b'9' | b'.' | b'[' | b'-' => {
                // The grammar has distinct name and type rules. Only the
                // latter includes array brackets and generic arguments.
                let typed = !matches!(kind, Tag::Class | Tag::Diagnostic | Tag::Version)
                    && !(first
                        && matches!(
                            kind,
                            Tag::Field
                                | Tag::Param
                                | Tag::Generic
                                | Tag::Alias
                                | Tag::Enum
                                | Tag::Operator
                                | Tag::Cast
                        ));
                cursor += 1;
                while let Some(&byte) = bytes.get(cursor) {
                    if !WORD[byte as usize] {
                        match byte {
                            b'[' | b']' | b'>' if typed => {}
                            b'<' if typed && &bytes[begin..cursor] != b"fun" => {}
                            b',' if typed
                                && bytes.get(cursor + 1).is_some_and(|b| {
                                    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'[' | b'*')
                                }) => {}
                            _ => break,
                        }
                    }
                    cursor += 1;
                }
                let word = &bytes[begin..cursor];
                let is_function = word == b"fun" && !type_word;
                let parameter = function_type
                    && (bytes[begin].is_ascii_alphabetic() || bytes[begin] == b'_')
                    && source[cursor..end]
                        .trim_start_matches([' ', '\t'])
                        .trim_start_matches('?')
                        .starts_with(':');
                let scopes: Scopes = match kind {
                    Tag::Class | Tag::Version => {
                        scopes!("support.class.lua")
                    }
                    Tag::Generic if first => scopes!("storage.type.generic.lua"),
                    Tag::Alias | Tag::Enum if first => scopes!("variable.lua"),
                    Tag::Param | Tag::Field if first => {
                        scopes!("entity.name.variable.lua")
                    }
                    Tag::Cast if first => scopes!("variable.other.lua"),
                    Tag::Diagnostic if first => scopes!("keyword.other.unit"),
                    Tag::Diagnostic => scopes!("support.class.lua"),
                    Tag::Operator if first => scopes!("support.function.library.lua"),
                    _ if is_function => scopes!("keyword.control.lua"),
                    _ if parameter => scopes!("entity.name.variable.lua"),
                    _ if word == b"async" => scopes!("entity.name.tag.lua"),
                    _ => scopes!("support.type.lua"),
                };
                if scopes == scopes!("support.type.lua") {
                    while cursor < end && matches!(bytes[cursor], b' ' | b'\t') {
                        cursor += 1;
                    }
                }
                plan.push_layer((begin as u32..cursor as u32).into(), scopes);
                if kind == Tag::Enum {
                    break;
                }
                if first
                    && matches!(kind, Tag::Field | Tag::Param)
                    && bytes.get(cursor) == Some(&b'?')
                {
                    if kind == Tag::Param {
                        plan.push_layer(
                            (cursor as u32..cursor as u32 + 1).into(),
                            scopes!("keyword.operator.lua"),
                        );
                    }
                    cursor += 1;
                }
                type_word = scopes == scopes!("support.type.lua");
                function_type |= scopes == scopes!("keyword.control.lua");
                first = false;
            }
            b'\'' | b'"' | b'`' if bytes[cursor] != b'`' || type_word => {
                cursor = string(plan, source, begin);
                type_word = false;
                first = false;
            }
            b'<' if !function_type && !matches!(kind, Tag::Version | Tag::Class) => {
                cursor += 1;
                while cursor < end && WORD[bytes[cursor] as usize] {
                    cursor += 1;
                }
                if cursor > begin + 1 && bytes.get(cursor) == Some(&b'>') {
                    cursor += 1;
                    plan.push_layer(
                        (begin as u32..cursor as u32).into(),
                        scopes!("storage.type.generic.lua"),
                    );
                } else {
                    cursor = begin + 1;
                }
            }
            b'<' | b'>' if !function_type && kind != Tag::Version => cursor += 1,
            b'(' | b')' if !function_type => {
                cursor += 1;
                if kind == Tag::Operator {
                    first = false;
                }
                if bytes[begin] == b')' {
                    type_word = false;
                }
            }
            b':' | b',' | b'?' | b'|' | b'{' | b'}' | b'`' | b'(' | b')' | b'<' | b'>' | b']' => {
                cursor += 1;
                if (bytes[begin] == b']' && kind != Tag::Field && !function_type)
                    || (bytes[begin] == b'{' && type_word)
                {
                    continue;
                }
                if kind == Tag::Generic && bytes[begin] == b',' {
                    first = true;
                }
                let scopes: Scopes = if kind == Tag::Diagnostic && bytes[begin] == b':' {
                    scopes!("keyword.operator.unit")
                } else {
                    scopes!("keyword.operator.lua")
                };
                let optional_return = kind == Tag::Return && !function_type && bytes[begin] == b'?';
                if !optional_return
                    && !(kind == Tag::Field && bytes[begin] == b']')
                    && !matches!(
                        kind,
                        Tag::Class | Tag::Generic | Tag::Diagnostic | Tag::Version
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

fn string(plan: &mut Builder, source: &str, start: usize) -> usize {
    let bytes = source.as_bytes();
    let mut cursor = start + 1;
    while cursor < bytes.len() && bytes[cursor] != bytes[start] {
        cursor += 1 + usize::from(bytes[cursor] == b'\\' && cursor + 1 < bytes.len());
    }
    cursor += usize::from(cursor < bytes.len());
    super::lexical::string(plan, source, (start as u32..cursor as u32).into(), false);
    cursor
}

fn alternative(plan: &mut Builder, source: &str, start: usize) {
    let bytes = source.as_bytes();
    let mut cursor = start + 1;
    while matches!(bytes.get(cursor), Some(b' ' | b'\t')) {
        cursor += 1;
    }
    cursor += usize::from(matches!(bytes.get(cursor), Some(b'>' | b'+')));
    plan.push_layer(
        (start as u32..cursor as u32).into(),
        scopes!("storage.type.annotation.lua"),
    );
    while cursor < bytes.len() {
        match bytes[cursor] {
            b'#' | b'@' => break,
            b'\'' | b'"' | b'`' => cursor = string(plan, source, cursor),
            _ => cursor += 1,
        }
    }
}
