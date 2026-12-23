//! Single-file Dart highlighting. Use [`parser`] directly for syntax events
//! and source spans.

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

/// Resolve names within one compilation unit, including selected `dart:core`
/// names. Member lookup follows explicit local types and unprefixed `extends`
/// clauses. Imports, mixins, and inferred receiver types are outside its scope.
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
