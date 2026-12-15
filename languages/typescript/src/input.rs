//! Fixed language identities and the program/expression source boundary.

use crate::{TypeScriptError, semantic, semantic_scope_defaults, syntax};
use lumink_core::{ByteRange, LanguageMetadata, Mode, TokenStreams};
use std::borrow::Cow;
use swc_next_ecma_ast::{SourceType, Span};
use swc_next_ecma_parser::{Lang, Options};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Profile {
    TypeScript,
    Tsx,
    JavaScript,
    Jsx,
    Json,
    Jsonc,
}

impl Profile {
    pub(super) fn metadata(self) -> &'static LanguageMetadata {
        macro_rules! metadata {
            ($id:literal, $fallbacks:expr) => {{
                static VALUE: LanguageMetadata = LanguageMetadata {
                    language: $id,
                    capture_names: syntax::CAPTURE_NAMES,
                    legend: semantic::LEGEND,
                    modes: &[Mode::SyntaxOnly, Mode::Combined],
                    semantic_fallbacks: $fallbacks,
                };
                &VALUE
            }};
        }
        match self {
            Self::TypeScript => metadata!("typescript", semantic_scope_defaults::TYPESCRIPT),
            Self::Tsx => metadata!("typescriptreact", semantic_scope_defaults::TSX),
            Self::JavaScript => metadata!("javascript", semantic_scope_defaults::JAVASCRIPT),
            Self::Jsx => metadata!("javascriptreact", semantic_scope_defaults::JSX),
            Self::Json => metadata!("json", &[]),
            Self::Jsonc => metadata!("jsonc", &[]),
        }
    }
    pub(super) fn options(self) -> Options {
        Options {
            lang: match self {
                Self::TypeScript => Lang::Ts,
                Self::Tsx => Lang::Tsx,
                Self::Jsx => Lang::Jsx,
                _ => Lang::Js,
            },
            source_type: if matches!(self, Self::JavaScript | Self::Jsx) {
                SourceType::Unambiguous
            } else {
                SourceType::Module
            },
            ..Options::default()
        }
    }
    pub(super) fn is_json(self) -> bool {
        matches!(self, Self::Json | Self::Jsonc)
    }
}

pub(super) struct Input<'source> {
    pub(super) text: Cow<'source, str>,
    pub(super) map: SourceMap,
}
impl<'source> Input<'source> {
    pub(super) fn new(source: &'source str, profile: Profile) -> Result<Self, TypeScriptError> {
        let wrapped = profile.is_json();
        let overhead = if wrapped { 3 } else { 0 };
        if source.len() > u32::MAX as usize - overhead {
            return Err(TypeScriptError::SourceTooLarge);
        }
        if !wrapped {
            return Ok(Self {
                text: Cow::Borrowed(source),
                map: SourceMap::Direct,
            });
        }
        // The fragment API discards recovery and lexer tokens on diagnostics.
        // Parenthesizing preserves both and makes root objects expressions.
        // A newline protects the closing delimiter from a trailing line comment.
        let mut text = String::with_capacity(source.len() + overhead);
        text.push('(');
        text.push_str(source);
        text.push_str("\n)");
        Ok(Self {
            text: Cow::Owned(text),
            map: SourceMap::Expression {
                length: source.len() as u32,
            },
        })
    }
}

#[derive(Clone, Copy)]
pub(super) enum SourceMap {
    Direct,
    Expression { length: u32 },
}
impl SourceMap {
    pub(super) fn range(self, span: Span) -> Option<ByteRange> {
        match self {
            Self::Direct => Some((span.start..span.end).into()),
            Self::Expression { length } => {
                let start = span.start.max(1);
                let end = span.end.min(1 + length);
                (start < end).then(|| ByteRange {
                    start: start - 1,
                    end: end - 1,
                })
            }
        }
    }
    pub(super) fn source(self, parsed: &str) -> &str {
        match self {
            Self::Direct => parsed,
            Self::Expression { length } => &parsed[1..1 + length as usize],
        }
    }
    pub(super) fn rebase(self, streams: &mut TokenStreams) {
        if matches!(self, Self::Direct) {
            return;
        }
        let (captures, semantic) = match streams {
            TokenStreams::Zed { captures, semantic } => (Some(captures), semantic),
            TokenStreams::Vscode { semantic, .. } | TokenStreams::SemanticOnly { semantic } => {
                (None, semantic)
            }
        };
        if let Some(captures) = captures {
            captures.retain_mut(|capture| {
                if let Some(range) = self.range(Span::new(capture.range.start, capture.range.end)) {
                    capture.range = range;
                    true
                } else {
                    false
                }
            });
        }
        semantic.retain_mut(|token| {
            if let Some(range) = self.range(Span::new(token.range.start, token.range.end)) {
                token.range = range;
                true
            } else {
                false
            }
        });
    }
}
