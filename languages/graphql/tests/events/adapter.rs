//! Run a reference parser through the same two sinks as the native language.

use lumink_core::{Language, LanguageMetadata, Mode, SemanticToken, TokenStreams};
use lumink_language_graphql::{
    Graphql, GraphqlError,
    parser::{EventSink, VscodeScopes, ZedCaptures},
};

pub trait ReferenceParser {
    fn parse(&mut self, source: &str, sink: &mut impl EventSink) -> Result<(), GraphqlError>;
}

pub struct Adapter<P>(pub P);

impl<P: ReferenceParser> Adapter<P> {
    fn vscode(&mut self, source: &str) -> Result<TokenStreams, GraphqlError> {
        let mut scopes = VscodeScopes::new(source)?;
        self.0.parse(source, &mut scopes)?;
        Ok(TokenStreams::Vscode {
            syntax: scopes.finish()?,
            semantic: Vec::new(),
        })
    }
}

impl<P: ReferenceParser> Language for Adapter<P> {
    type Error = GraphqlError;

    fn metadata(&self) -> &'static LanguageMetadata {
        Graphql.metadata()
    }

    fn collect_tokens(&mut self, source: &str, mode: Mode) -> Result<TokenStreams, GraphqlError> {
        if mode == Mode::SemanticOnly {
            return Err(GraphqlError::UnsupportedMode);
        }
        let mut captures = ZedCaptures::default();
        self.0.parse(source, &mut captures)?;
        Ok(TokenStreams::Zed {
            captures: captures.finish(),
            semantic: Vec::new(),
        })
    }

    fn collect_vscode_tokens(
        &mut self,
        source: &str,
        _mode: Mode,
    ) -> Option<Result<TokenStreams, GraphqlError>> {
        Some(self.vscode(source))
    }

    fn collect_semantic_tokens(&mut self, _: &str) -> Result<Vec<SemanticToken>, GraphqlError> {
        Err(GraphqlError::UnsupportedSemantic)
    }
}
