//! Dart highlighting with syntax events and optional single-file bindings.
//! Use [`lumink_parser_dart`] directly for source spans and syntax events.
//!
//! [`Dart`] supports Zed captures and VS Code TextMate scope stacks. Both
//! projections use the same syntax facts. Only Combined and SemanticOnly
//! collect declarations and resolve names. Explicit local types can identify
//! method tear-offs and enum shorthand in initializers. Metadata targets and
//! forwarded constructor parameters use the same member scopes.
//! Common `dart:core` classes and the `override`
//! and `pragma` annotations are recognized without an SDK or project index.
//!
//! Member lookup is bounded and follows only unprefixed local `extends`
//! clauses. Imported libraries, mixin application and inferred receiver
//! types are outside the scope of this highlighter.

use lumink_core::{InvalidOutput, Language, LanguageMetadata, Mode, SyntaxMode, TokenStreams};
pub use lumink_parser_dart as parser;

mod collect;
mod semantic;
mod syntax;

static METADATA: LanguageMetadata = LanguageMetadata::new(
    "dart",
    syntax::CAPTURES,
    semantic::LEGEND,
    &[Mode::SyntaxOnly, Mode::Combined, Mode::SemanticOnly],
);

/// A stateless highlighter. Binding state belongs to one compilation unit.
#[derive(Clone, Copy, Debug, Default)]
pub struct Dart;

impl Language for Dart {
    type Error = InvalidOutput;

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
