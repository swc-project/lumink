//! Syntax-only GraphQL highlighting for executable documents and SDL.

use lumink_core::{
    Language, LanguageMetadata, Legend, Mode, SemanticToken, SyntaxMode, TokenStreams,
};

mod collect;
mod vscode;
mod walk;
mod zed;

static METADATA: LanguageMetadata = LanguageMetadata::new(
    "graphql",
    zed::CAPTURE_NAMES,
    Legend {
        token_types: &[],
        token_modifiers: &[],
    },
    &[Mode::SyntaxOnly, Mode::Combined],
);

/// GraphQL queries, mutations, subscriptions, fragments and schema definitions.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Graphql;

/// An unsupported request, source-size failure or invalid syntax projection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GraphqlError {
    SourceTooLarge,
    UnsupportedMode,
    UnsupportedSemantic,
    Syntax(lumink_core::InvalidOutput),
}

impl std::fmt::Display for GraphqlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SourceTooLarge => {
                f.write_str("GraphQL source exceeds the supported 32-bit byte range")
            }
            Self::UnsupportedMode => f.write_str("GraphQL requires syntax highlighting"),
            Self::UnsupportedSemantic => f.write_str("GraphQL does not provide semantic tokens"),
            Self::Syntax(error) => write!(f, "GraphQL syntax output: {error}"),
        }
    }
}

impl std::error::Error for GraphqlError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Syntax(error) => Some(error),
            _ => None,
        }
    }
}

impl Language for Graphql {
    type Error = GraphqlError;
    fn metadata(&self) -> &'static LanguageMetadata {
        &METADATA
    }

    fn collect_tokens(&mut self, source: &str, mode: Mode) -> Result<TokenStreams, Self::Error> {
        if mode == Mode::SemanticOnly {
            return Err(GraphqlError::UnsupportedMode);
        }
        collect::collect(source, SyntaxMode::Zed)
    }

    fn collect_vscode_tokens(
        &mut self,
        source: &str,
        _mode: Mode,
    ) -> Option<Result<TokenStreams, Self::Error>> {
        Some(collect::collect(source, SyntaxMode::Vscode))
    }

    fn collect_semantic_tokens(&mut self, _: &str) -> Result<Vec<SemanticToken>, Self::Error> {
        Err(GraphqlError::UnsupportedSemantic)
    }
}
