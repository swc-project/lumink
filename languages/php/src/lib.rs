//! Syntax highlighting for PHP embedded in templates.

use lumink_core::{Language, LanguageMetadata, Legend, Mode, SemanticToken, TokenStreams};

mod collect;
mod phpdoc;
mod strings;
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

/// Only PHP regions receive syntax styles. Surrounding text keeps the
/// document style. Combined mode adds no semantic tokens.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Php;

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
