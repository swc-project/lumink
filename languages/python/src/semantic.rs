//! File-local definition identity for Pyrefly's advertised semantic overlay.

use lumink_core::{Legend, SemanticToken, TokenTypeId};
use ruff_text_size::TextRange;

mod declarations;
mod disabled;
mod evidence;
mod reachability;
mod scope;
mod walk;

pub(super) use walk::collect;

pub(super) const LEGEND: Legend = Legend {
    token_types: &[
        "namespace",
        "type",
        "class",
        "enum",
        "interface",
        "struct",
        "typeParameter",
        "parameter",
        "variable",
        "property",
        "enumMember",
        "event",
        "function",
        "method",
        "macro",
        "keyword",
        "modifier",
        "comment",
        "string",
        "number",
        "regexp",
        "operator",
        "decorator",
    ],
    token_modifiers: &[
        "declaration",
        "definition",
        "readonly",
        "static",
        "deprecated",
        "abstract",
        "async",
        "modification",
        "documentation",
        "defaultLibrary",
        "selfParameter",
        "byteString",
        "escapeSequence",
        "formatPlaceholder",
        "formatSpecifier",
        "formatString",
        "rawString",
        "stringPrefix",
        "templateString",
    ],
};

#[repr(u32)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Kind {
    Namespace = 0,
    Class = 2,
    Interface = 4,
    TypeParameter = 6,
    EnumMember = 10,
    Parameter = 7,
    Variable = 8,
    Property = 9,
    Function = 12,
    Method = 13,
}

const READONLY: u32 = 1 << 2;
const DEFAULT_LIBRARY: u32 = 1 << 9;
const SELF_PARAMETER: u32 = 1 << 10;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Fact {
    kind: Kind,
    modifiers: u32,
}

impl Fact {
    const fn new(kind: Kind) -> Self {
        Self { kind, modifiers: 0 }
    }

    fn parameter(name: &str) -> Self {
        Self {
            kind: Kind::Parameter,
            modifiers: if matches!(name, "self" | "cls") {
                SELF_PARAMETER
            } else {
                0
            },
        }
    }

    fn assignment(name: &str) -> Self {
        Self {
            kind: Kind::Variable,
            modifiers: if name.chars().eq(name.chars().flat_map(char::to_uppercase)) {
                READONLY
            } else {
                0
            },
        }
    }
}

pub(super) fn project(source: &str, facts: Vec<(TextRange, Fact)>) -> Vec<SemanticToken> {
    let mut multiline = false;
    // Resolved facts and semantic tokens have the same compact layout. Consuming
    // the iterator lets collection reuse that storage for line-local tokens.
    let mut output: Vec<_> = facts
        .into_iter()
        .filter_map(|(range, fact)| {
            let start = range.start().to_usize();
            let end = range.end().to_usize();
            let text = source.get(start..end)?;
            let end = if text.contains('\n') {
                multiline = true;
                end
            } else {
                let content = text.strip_suffix('\r').unwrap_or(text);
                if content.is_empty() || content.contains('\r') {
                    return None;
                }
                start + content.len()
            };
            Some(SemanticToken {
                range: (start as u32..end as u32).into(),
                kind: TokenTypeId(fact.kind as u32),
                modifiers: fact.modifiers,
            })
        })
        .collect();
    if multiline {
        let unsplit = output;
        output = Vec::with_capacity(unsplit.len());
        for token in unsplit {
            emit_lines(source, token, &mut output);
        }
    }
    output.sort_by_key(|token| (token.range.start, token.range.end));
    output.dedup_by(|right, left| right.range == left.range);
    output
}

fn emit_lines(source: &str, token: SemanticToken, output: &mut Vec<SemanticToken>) {
    let start = token.range.start as usize;
    let end = token.range.end as usize;
    let Some(text) = source.get(start..end) else {
        return;
    };
    let mut cursor = start;
    // Match the server's line-local LSP encoder, including CRLF handling.
    for line in text.split_inclusive('\n') {
        let content = line.strip_suffix('\n').unwrap_or(line);
        let content = content.strip_suffix('\r').unwrap_or(content);
        if !content.is_empty() && !content.contains('\r') {
            output.push(SemanticToken {
                range: (cursor as u32..(cursor + content.len()) as u32).into(),
                kind: token.kind,
                modifiers: token.modifiers,
            });
        }
        cursor += line.len();
    }
}
