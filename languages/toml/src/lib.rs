//! Recovering TOML 1.1 highlighting from `toml_parser` events.
//!
//! The semantic vocabulary and defaults follow Tombi 1.10.0. Syntax vocabularies
//! follow Zed's TOML extension 1.1.0 and Even Better TOML 0.21.2. Neither server
//! nor editor runs at runtime.

use lumink_core::{Language, LanguageMetadata, Legend, Mode, TokenStreams};

mod collect;
mod syntax;
mod vscode;

static METADATA: LanguageMetadata = LanguageMetadata {
    language: "toml",
    capture_names: collect::CAPTURE_NAMES,
    semantic_fallbacks: &[],
    legend: Legend {
        token_types: collect::TOKEN_TYPES,
        token_modifiers: &[],
    },
    modes: &[Mode::SyntaxOnly, Mode::Combined, Mode::SemanticOnly],
};

/// TOML highlighting with error recovery. The parser accepts TOML 1.1 syntax
/// regardless of the document's version directive.
#[derive(Clone, Copy, Debug, Default)]
pub struct Toml;

/// A source-size or syntax-output failure at the language boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TomlError {
    SourceTooLarge,
    Syntax(lumink_core::InvalidOutput),
}

impl std::fmt::Display for TomlError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SourceTooLarge => {
                formatter.write_str("source exceeds the TOML parser byte range")
            }
            Self::Syntax(error) => write!(formatter, "TOML syntax output: {error}"),
        }
    }
}

impl std::error::Error for TomlError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Syntax(error) => Some(error),
            _ => None,
        }
    }
}

impl Language for Toml {
    type Error = TomlError;

    fn metadata(&self) -> &'static LanguageMetadata {
        &METADATA
    }

    fn collect_tokens(&mut self, source: &str, mode: Mode) -> Result<TokenStreams, Self::Error> {
        u32::try_from(source.len()).map_err(|_| TomlError::SourceTooLarge)?;
        Ok(collect::collect(source, mode))
    }

    fn collect_vscode_tokens(
        &mut self,
        source: &str,
        mode: Mode,
    ) -> Option<Result<TokenStreams, Self::Error>> {
        Some((|| {
            u32::try_from(source.len()).map_err(|_| TomlError::SourceTooLarge)?;
            collect::collect_vscode(source, mode).map_err(TomlError::Syntax)
        })())
    }
}
