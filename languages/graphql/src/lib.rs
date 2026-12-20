//! Syntax-only GraphQL highlighting for executable documents and SDL.
//!
//! [`Graphql`] streams byte-ranged syntax events directly into Zed captures
//! or VS Code scope stacks. The [`parser`] can also stream events into
//! [`ZedCaptures`] or [`VscodeScopes`] directly. Semantic tokens and schema
//! resolution are unsupported.

use lumink_core::{Language, LanguageMetadata, Legend, Mode, SemanticToken, TokenStreams};

mod vscode;
mod zed;

pub use lumink_graphql_parser as parser;
pub use vscode::VscodeScopes;
pub use zed::ZedCaptures;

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
        u32::try_from(source.len()).map_err(|_| GraphqlError::SourceTooLarge)?;
        let mut captures = ZedCaptures::default();
        parser::parse_with(source, &mut captures);
        Ok(TokenStreams::Zed {
            captures: captures.finish(),
            semantic: Vec::new(),
        })
    }

    fn collect_vscode_tokens(
        &mut self,
        source: &str,
        _mode: Mode,
    ) -> Option<Result<TokenStreams, Self::Error>> {
        Some(vscode::collect(source))
    }

    fn collect_semantic_tokens(&mut self, _: &str) -> Result<Vec<SemanticToken>, Self::Error> {
        Err(GraphqlError::UnsupportedSemantic)
    }
}
