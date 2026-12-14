//! Select prerequisites, preserve ordered analysis, then project original tokens.

use emmylua_parser::{LuaSyntaxNode, LuaSyntaxToken};
use lumink_core::{Mode, SemanticToken, SyntaxMode, TokenStreams};

use crate::{LuaError, LuaVersion, semantic, syntax, vscode, walk};

pub(super) fn collect(
    root: &LuaSyntaxNode,
    source: &str,
    version: LuaVersion,
    mode: Mode,
    syntax: SyntaxMode,
) -> Result<TokenStreams, LuaError> {
    match (mode, syntax) {
        (Mode::SyntaxOnly, SyntaxMode::Zed) => {
            syntax_only(root, source, syntax::Collector::new(source))
        }
        (Mode::SyntaxOnly, SyntaxMode::Vscode) => {
            syntax_only(root, source, vscode::Collector::new(source))
        }
        (Mode::SemanticOnly, _) => run(root, source, version, ()),
        (Mode::Combined, SyntaxMode::Zed) => {
            run(root, source, version, syntax::Collector::new(source))
        }
        (Mode::Combined, SyntaxMode::Vscode) => {
            run(root, source, version, vscode::Collector::new(source))
        }
    }
}

fn syntax_only(
    root: &LuaSyntaxNode,
    source: &str,
    mut syntax: impl SyntaxCollector,
) -> Result<TokenStreams, LuaError> {
    let tokens = walk::collect(root, &mut syntax);
    let mut projection = syntax.into_projection();
    for token in tokens {
        projection.token(&token);
    }
    projection.finish(source, Vec::new())
}

fn run<S: SyntaxCollector>(
    root: &LuaSyntaxNode,
    source: &str,
    version: LuaVersion,
    syntax: S,
) -> Result<TokenStreams, LuaError> {
    let mut passes = (semantic::Preparation::new(source, version), syntax);
    let tokens = walk::collect(root, &mut passes);
    let (semantic, syntax) = passes;
    let mut syntax = syntax.into_projection();
    // Annotation identities precede annotation values; those values precede
    // execution-ordered scopes. Neither prerequisite can be fused into that walk.
    let mut semantic = semantic.resolve(root);
    // Reuse the original leaves in source order without rebuilding their
    // parent cursors in a second traversal.
    for token in tokens {
        semantic.token(&token);
        syntax.token(&token);
    }
    syntax.finish(source, semantic.finish())
}

trait SyntaxCollector: walk::Pass {
    type Projection: TokenProjection;
    fn into_projection(self) -> Self::Projection;
}

trait TokenProjection {
    fn token(&mut self, _token: &LuaSyntaxToken) {}
    fn finish(self, source: &str, semantic: Vec<SemanticToken>) -> Result<TokenStreams, LuaError>;
}

impl SyntaxCollector for () {
    type Projection = ();

    fn into_projection(self) -> Self::Projection {}
}

impl TokenProjection for () {
    fn finish(self, _: &str, semantic: Vec<SemanticToken>) -> Result<TokenStreams, LuaError> {
        Ok(TokenStreams::SemanticOnly { semantic })
    }
}

impl<'source> SyntaxCollector for syntax::Collector<'source> {
    type Projection = syntax::Projection<'source>;

    fn into_projection(self) -> Self::Projection {
        self.into_projection()
    }
}

impl TokenProjection for syntax::Projection<'_> {
    fn token(&mut self, token: &LuaSyntaxToken) {
        self.token(token);
    }

    fn finish(self, _: &str, semantic: Vec<SemanticToken>) -> Result<TokenStreams, LuaError> {
        Ok(TokenStreams::Zed {
            captures: self.finish(),
            semantic,
        })
    }
}

impl<'source> SyntaxCollector for vscode::Collector<'source> {
    type Projection = vscode::Projection<'source>;

    fn into_projection(self) -> Self::Projection {
        self.into_projection()
    }
}

impl TokenProjection for vscode::Projection<'_> {
    fn token(&mut self, token: &LuaSyntaxToken) {
        self.token(token);
    }

    fn finish(self, source: &str, semantic: Vec<SemanticToken>) -> Result<TokenStreams, LuaError> {
        Ok(TokenStreams::Vscode {
            syntax: self.finish(source).map_err(LuaError::Syntax)?,
            semantic,
        })
    }
}

#[cfg(test)]
thread_local! {
    static SYNTAX_COLLECTIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn record_syntax_collection() {
    SYNTAX_COLLECTIONS.set(SYNTAX_COLLECTIONS.get() + 1);
}

#[cfg(test)]
mod tests {
    use lumink_core::Language;

    use super::*;
    use crate::Lua;

    #[test]
    fn semantic_only_replays_only_comment_leaves() {
        let source = "local x = 1\r\n---@type string\r\nlocal 名 = '😀'\r\n";
        let tree = Lua::default().parse(source).unwrap();
        let root = tree.get_red_root();
        let mut passes = (semantic::Preparation::new(source, LuaVersion::Lua54), ());
        let tokens = walk::collect(&root, &mut passes);
        let comment: String = tokens.iter().map(|token| token.text()).collect();
        assert_eq!(comment, "---@type string");
    }

    #[test]
    fn semantic_requests_select_no_syntax_collector() {
        let source = "---@class Record\n---@field run fun()\nlocal record = {}\nrecord.run()";
        let mut language = Lua::default();
        let before = SYNTAX_COLLECTIONS.get();
        let semantic = language.collect_semantic_tokens(source).unwrap();
        assert_eq!(SYNTAX_COLLECTIONS.get(), before);
        for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
            let combined = language.collect(source, Mode::Combined, syntax).unwrap();
            assert_eq!(combined.into_semantic_tokens(), semantic);
        }
        assert_eq!(SYNTAX_COLLECTIONS.get(), before + 2);
    }
}
