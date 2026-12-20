//! Lexical tag and directive scopes for the stock VS Code grammar.
use super::{Scopes, scopes};

pub(super) fn tag(token: &str, yaml_1_0: bool, mut push: impl FnMut(u32, u32, Scopes)) {
    let end = token.len() as u32;
    let (body_start, body_end) = if yaml_1_0 {
        push(0, end, scopes!("storage.type.tag.yaml"));
        let (width, scopes): (u32, Scopes) = if token == "!" {
            (1, scopes!("punctuation.definition.tag.non-specific.yaml"))
        } else if token.starts_with("!!") {
            (2, scopes!("punctuation.definition.tag.private.yaml"))
        } else {
            (1, scopes!("punctuation.definition.tag.global.yaml"))
        };
        push(0, width, scopes);
        (width, end)
    } else if token == "!" {
        push(
            0,
            end,
            scopes!(
                "storage.type.tag.non-specific.yaml",
                "punctuation.definition.tag.non-specific.yaml"
            ),
        );
        return;
    } else if token.starts_with("!<") {
        push(0, end, scopes!("storage.type.tag.verbatim.yaml"));
        push(0, 2, scopes!("punctuation.definition.tag.begin.yaml"));
        (2, end - u32::from(token.ends_with('>')))
    } else {
        push(0, end, scopes!("storage.type.tag.shorthand.yaml"));
        let body_start = if token.starts_with("!!") {
            push(0, 2, scopes!("punctuation.definition.tag.secondary.yaml"));
            2
        } else if let Some(handle) = token[1..].find('!').filter(|&i| {
            i > 0
                && token[1..=i]
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        }) {
            let close = handle as u32 + 1;
            push(0, 1, scopes!("punctuation.definition.tag.named.yaml"));
            push(
                close,
                close + 1,
                scopes!("punctuation.definition.tag.named.yaml"),
            );
            close + 1
        } else {
            push(0, 1, scopes!("punctuation.definition.tag.primary.yaml"));
            1
        };
        (body_start, end)
    };
    escapes(token, body_start, body_end, yaml_1_0, &mut push);
    if body_end < end {
        push(
            body_end,
            end,
            scopes!("punctuation.definition.tag.end.yaml"),
        );
    }
}

fn escapes(
    token: &str,
    start: u32,
    end: u32,
    yaml_1_0: bool,
    push: &mut impl FnMut(u32, u32, Scopes),
) {
    let mut chars = token[start as usize..end as usize]
        .char_indices()
        .peekable();
    while let Some((index, ch)) = chars.next() {
        let offset = start + index as u32;
        if yaml_1_0 && ch == '^' {
            push(
                offset,
                offset + 1,
                scopes!("punctuation.definition.tag.prefix.yaml"),
            );
        }
        if ch != '%' {
            continue;
        }
        let mut valid = true;
        let mut width = 1;
        for _ in 0..2 {
            let Some((_, next)) = chars.next_if(|&(_, c)| !c.is_whitespace()) else {
                valid = false;
                break;
            };
            valid &= next.is_ascii_hexdigit();
            width += next.len_utf8() as u32;
        }
        let scope: Scopes = if valid {
            scopes!("constant.character.escape.unicode.8-bit.yaml")
        } else {
            scopes!("invalid.illegal.constant.character.escape.unicode.8-bit.yaml")
        };
        push(offset, offset + width, scope);
        // A malformed percent escape can contain a legacy prefix marker.
        if yaml_1_0 && !valid {
            for (i, _) in token[offset as usize..(offset + width) as usize].match_indices('^') {
                let at = offset + i as u32;
                push(
                    at,
                    at + 1,
                    scopes!("punctuation.definition.tag.prefix.yaml"),
                );
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Version {
    V1_0,
    V1_1,
    V1_2,
    V1_3,
}

impl Version {
    pub(super) fn scopes(self) -> Scopes {
        match self {
            Self::V1_0 => scopes!("meta.1.0.yaml"),
            Self::V1_1 => scopes!("meta.1.1.yaml"),
            Self::V1_2 => scopes!("meta.1.2.yaml"),
            Self::V1_3 => scopes!("meta.1.3.yaml"),
        }
    }
}

pub(super) enum Directive {
    Version(Version),
    Tag,
    Reserved(usize),
}

pub(super) fn classify(token: &str) -> Directive {
    let end = token.find([' ', '\t']).unwrap_or(token.len());
    let word = token[end..].split_ascii_whitespace().next();
    match (&token[..end], word) {
        ("%YAML:1.0", _) => Directive::Version(Version::V1_0),
        ("%YAML", Some("1.1")) => Directive::Version(Version::V1_1),
        ("%YAML", Some("1.2")) => Directive::Version(Version::V1_2),
        ("%YAML", Some("1.3")) => Directive::Version(Version::V1_3),
        ("%TAG", Some(handle)) if handle.starts_with('!') => Directive::Tag,
        _ => Directive::Reserved(end),
    }
}

#[derive(Clone, Copy)]
pub(super) enum ReservedWord {
    Name,
    Parameter,
}

pub(super) fn reserved_words(
    token: &str,
    mut at: usize,
    mut word: ReservedWord,
    mut push: impl FnMut(u32, u32, Scopes),
) {
    while at < token.len() {
        let start = at;
        let rest = &token[at..];
        let scope: Scopes = if rest.starts_with([' ', '\t']) {
            at = token.len() - rest.trim_start_matches([' ', '\t']).len();
            scopes!("punctuation.whitespace.separator.yaml")
        } else {
            at += rest.find([' ', '\t']).unwrap_or(rest.len());
            match std::mem::replace(&mut word, ReservedWord::Parameter) {
                ReservedWord::Name => scopes!("string.unquoted.directive-name.yaml"),
                ReservedWord::Parameter => scopes!("string.unquoted.directive-parameter.yaml"),
            }
        };
        push(start as u32, at as u32, scope);
    }
}

pub(super) fn directive(token: &str, mut push: impl FnMut(u32, u32, Scopes)) {
    push(0, 1, scopes!("punctuation.definition.directive.begin.yaml"));
    match classify(token) {
        Directive::Version(_) => {
            let value = token[5..].trim_start_matches([' ', '\t', ':']);
            let start = (token.len() - value.len()) as u32;
            let end = start + value.find([' ', '\t']).unwrap_or(value.len()) as u32;
            push(1, 5, scopes!("keyword.other.directive.yaml.yaml"));
            push(5, start, scopes!("punctuation.whitespace.separator.yaml"));
            push(start, end, scopes!("constant.numeric.yaml-version.yaml"));
            if end < token.len() as u32 {
                let extra = token[end as usize..].trim_start_matches([' ', '\t']);
                let offset = (token.len() - extra.len()) as u32;
                push(
                    end,
                    offset,
                    scopes!("punctuation.whitespace.separator.yaml"),
                );
                push(
                    offset,
                    token.len() as u32,
                    scopes!("invalid.illegal.unrecognized.yaml"),
                );
            }
        }
        Directive::Tag => tag_directive(token, push),
        Directive::Reserved(name_end) => {
            push(
                1,
                name_end as u32,
                scopes!("keyword.other.directive.other.yaml"),
            );
            reserved_words(token, name_end, ReservedWord::Name, push);
        }
    }
}

fn tag_directive(token: &str, mut push: impl FnMut(u32, u32, Scopes)) {
    let rest = token[4..].trim_start_matches([' ', '\t']);
    let handle_end = rest.find([' ', '\t']).unwrap_or(rest.len());
    let handle = &rest[..handle_end];
    let end = token.len() as u32;
    let handle_start = end - rest.len() as u32;
    let handle_end = handle_start + handle.len() as u32;
    push(1, 4, scopes!("keyword.other.directive.tag.yaml"));
    push(
        4,
        handle_start,
        scopes!("punctuation.whitespace.separator.yaml"),
    );
    push(
        handle_start,
        handle_end,
        scopes!("storage.type.tag-handle.yaml"),
    );
    push(
        handle_start,
        handle_start + 1,
        scopes!("punctuation.definition.tag.begin.yaml"),
    );
    if handle.len() > 1 && handle.ends_with('!') {
        push(
            handle_end - 1,
            handle_end,
            scopes!("punctuation.definition.tag.end.yaml"),
        );
    }
    let tail = &token[handle_end as usize..];
    let prefix = tail.trim_start_matches([' ', '\t']);
    let prefix_start = end - prefix.len() as u32;
    if handle_end < prefix_start {
        push(
            handle_end,
            prefix_start,
            scopes!("punctuation.whitespace.separator.yaml"),
        );
    }
    if prefix_start < end {
        push(prefix_start, end, scopes!("support.type.tag-prefix.yaml"));
        escapes(token, prefix_start, end, false, &mut push);
    }
}
