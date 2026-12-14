//! PHP syntax highlighting from Mago's recovering concrete syntax tree.
//!
//! Zed captures and VS Code scopes cover PHP regions. Semantic analysis is deferred.

use lumink_core::{Language, LanguageMetadata, Legend, Mode, SemanticToken, TokenStreams};

mod collect;
mod syntax;
mod vscode;

static METADATA: LanguageMetadata = LanguageMetadata::new(
    "php",
    syntax::CAPTURE_NAMES,
    Legend {
        token_types: &[],
        token_modifiers: &[],
    },
    &[Mode::SyntaxOnly, Mode::Combined],
);

/// PHP regions in a single file; surrounding template text retains its base style.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Php;

/// A source-size, coloring-mode or syntax-output failure at the adapter boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PhpError {
    SourceTooLarge,
    UnsupportedMode,
    Syntax(lumink_core::InvalidOutput),
}

impl std::fmt::Display for PhpError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SourceTooLarge => {
                formatter.write_str("PHP source exceeds the supported 32-bit byte range")
            }
            Self::UnsupportedMode => formatter.write_str("PHP requires syntax highlighting"),
            Self::Syntax(error) => write!(formatter, "PHP syntax output: {error}"),
        }
    }
}

impl std::error::Error for PhpError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Syntax(error) => Some(error),
            _ => None,
        }
    }
}

impl Language for Php {
    type Error = PhpError;

    fn metadata(&self) -> &'static LanguageMetadata {
        &METADATA
    }

    fn collect_tokens(&mut self, source: &str, mode: Mode) -> Result<TokenStreams, Self::Error> {
        if mode == Mode::SemanticOnly {
            return Err(PhpError::UnsupportedMode);
        }
        collect::collect(source, lumink_core::SyntaxMode::Zed)
    }

    fn collect_semantic_tokens(&mut self, _: &str) -> Result<Vec<SemanticToken>, Self::Error> {
        Ok(Vec::new())
    }

    fn collect_vscode_tokens(
        &mut self,
        source: &str,
        _mode: Mode,
    ) -> Option<Result<TokenStreams, Self::Error>> {
        Some(collect::collect(source, lumink_core::SyntaxMode::Vscode))
    }
}
