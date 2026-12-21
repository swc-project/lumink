//! Single-file Go highlighting.
//!
//! [`Go`] resolves declarations and projects syntax into the selected editor
//! vocabulary. Use [`lumink_parser_go`] directly for source spans and syntax events.

use lumink_core::{Language, LanguageMetadata, Mode, SemanticFallback, SyntaxMode, TokenStreams};

mod collect;
mod format;
mod semantic;
mod syntax;
mod vscode;

static METADATA: LanguageMetadata = LanguageMetadata {
    language: "go",
    capture_names: syntax::CAPTURE_NAMES,
    legend: semantic::LEGEND,
    modes: &[Mode::SyntaxOnly, Mode::Combined, Mode::SemanticOnly],
    semantic_fallbacks: &[
        SemanticFallback::new(Some("variable"), &["readonly"], &["constant"]),
        SemanticFallback::new(Some("string"), &["format"], &["string.special"]),
    ],
};

/// A Go source highlighter. Each request owns its parser and scope tables.
///
/// The event parser handles method type parameters and generic receivers.
/// Incomplete statements and declarations receive lexical highlighting.
/// Binding analysis continues for the remaining complete productions.
#[derive(Clone, Copy, Debug, Default)]
pub struct Go;

#[derive(Debug)]
pub enum GoError {
    SourceTooLarge,
    Syntax(lumink_core::InvalidOutput),
}

impl std::fmt::Display for GoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Syntax(error) => write!(f, "syntax output: {error}"),
            Self::SourceTooLarge => f.write_str("Go source exceeds the UTF-8 byte range"),
        }
    }
}

impl std::error::Error for GoError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Syntax(error) => Some(error),
            _ => None,
        }
    }
}

impl Language for Go {
    type Error = GoError;

    fn metadata(&self) -> &'static LanguageMetadata {
        &METADATA
    }

    fn collect_tokens(&mut self, source: &str, mode: Mode) -> Result<TokenStreams, Self::Error> {
        collect::collect(source, mode, SyntaxMode::Zed)
    }

    fn collect_vscode_tokens(
        &mut self,
        source: &str,
        mode: Mode,
    ) -> Option<Result<TokenStreams, Self::Error>> {
        Some(collect::collect(source, mode, SyntaxMode::Vscode))
    }
}
