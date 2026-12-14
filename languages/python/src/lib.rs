//! Python highlighting from one recovering Ruff parse and two token streams.

use lumink_core::{Language, LanguageMetadata, Mode, SemanticToken, SyntaxMode, TokenStreams};

mod collect;
mod semantic;
mod syntax;
mod vscode;
mod walk;

static METADATA: LanguageMetadata = LanguageMetadata {
    language: "python",
    capture_names: syntax::CAPTURE_NAMES,
    legend: semantic::LEGEND,
    modes: &[Mode::SyntaxOnly, Mode::Combined],
    semantic_fallbacks: &[],
};

/// Python 3.15 modules and stub syntax with file-local semantic evidence.
#[derive(Clone, Copy, Debug, Default)]
pub struct Python;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PythonError {
    SourceTooLarge,
    Syntax(lumink_core::InvalidOutput),
    UnsupportedMode,
}

impl std::fmt::Display for PythonError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Syntax(error) => write!(f, "syntax output: {error}"),
            Self::SourceTooLarge => f.write_str("source exceeds the Ruff byte range"),
            Self::UnsupportedMode => f.write_str("Python requires syntax highlighting"),
        }
    }
}

impl std::error::Error for PythonError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Syntax(error) => Some(error),
            _ => None,
        }
    }
}

impl Language for Python {
    type Error = PythonError;

    fn metadata(&self) -> &'static LanguageMetadata {
        &METADATA
    }

    fn collect_tokens(&mut self, source: &str, mode: Mode) -> Result<TokenStreams, Self::Error> {
        if mode == Mode::SemanticOnly {
            return Err(PythonError::UnsupportedMode);
        }
        collect::collect(source, mode, SyntaxMode::Zed)
    }

    fn collect_vscode_tokens(
        &mut self,
        source: &str,
        mode: Mode,
    ) -> Option<Result<TokenStreams, Self::Error>> {
        Some(collect::collect(source, mode, SyntaxMode::Vscode))
    }

    fn collect_semantic_tokens(&mut self, source: &str) -> Result<Vec<SemanticToken>, Self::Error> {
        collect::collect(source, Mode::SemanticOnly, SyntaxMode::Zed)
            .map(TokenStreams::into_semantic_tokens)
    }
}
