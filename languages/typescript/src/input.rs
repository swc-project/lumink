//! Language identities and ECMAScript parser options.

use crate::{semantic, semantic_scope_defaults, syntax};
use lumink_core::{LanguageMetadata, Mode};
use swc_next_ecma_ast::SourceType;
use swc_next_ecma_parser::{Lang, Options};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Profile {
    TypeScript,
    Tsx,
    JavaScript,
    Jsx,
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
        }
    }
    pub(super) fn options(self) -> Options {
        Options {
            lang: match self {
                Self::TypeScript => Lang::Ts,
                Self::Tsx => Lang::Tsx,
                Self::Jsx => Lang::Jsx,
                Self::JavaScript => Lang::Js,
            },
            source_type: if matches!(self, Self::JavaScript | Self::Jsx) {
                SourceType::Unambiguous
            } else {
                SourceType::Module
            },
            ..Options::default()
        }
    }
}
