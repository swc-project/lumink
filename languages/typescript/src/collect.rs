//! Bind once, collect facts in one composed AST walk, then project real tokens.

use lumink_core::{Mode, SemanticToken, SyntaxMode, TokenStreams};
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::AstCtx;
use swc_next_ecma_parser::{Parser, Token, TokenParserConfig};
use swc_next_ecma_semantic::AnalyzeOptions;

use crate::input::{Input, Profile};
use crate::{TypeScriptError, semantic, syntax, vscode, walk};

pub(super) fn collect_token_streams(
    source: &str,
    profile: Profile,
    builtins: bool,
    mode: Mode,
    syntax: SyntaxMode,
) -> Result<TokenStreams, TypeScriptError> {
    let input = Input::new(source, profile)?;
    let allocator = Allocator::default();
    let parsed = Parser::init(
        &allocator,
        &input.text,
        profile.options(),
        TokenParserConfig,
    )
    .parse();
    let context = &parsed.ast;
    let ast = crate::ast::read(context);
    let tokens = &parsed.tokens;
    let mut streams = match (mode, syntax) {
        (Mode::SemanticOnly, _) => {
            let (semantic, ()) = collect(context, tokens, mode, builtins, ());
            TokenStreams::SemanticOnly { semantic }
        }
        (_, SyntaxMode::Zed) => {
            let collector = syntax::Collector::new(ast, tokens, profile);
            let (semantic, captures) = collect(context, tokens, mode, builtins, collector);
            TokenStreams::Zed { captures, semantic }
        }
        (_, SyntaxMode::Vscode) => {
            let (semantic, syntax) = if profile.is_json() {
                let collector = vscode::json::Collector::new(ast, tokens, profile, input.map);
                collect(context, tokens, mode, builtins, collector)
            } else {
                let collector = vscode::Collector::new(ast, tokens, profile, input.map);
                collect(context, tokens, mode, builtins, collector)
            };
            TokenStreams::Vscode {
                syntax: syntax.map_err(TypeScriptError::Syntax)?,
                semantic,
            }
        }
    };
    input.map.rebase(&mut streams);
    Ok(streams)
}

fn collect<P: TokenProjection>(
    context: &AstCtx<'_>,
    tokens: &[Token],
    mode: Mode,
    builtins: bool,
    mut syntax: impl SyntaxCollector<Projection = P>,
) -> (Vec<SemanticToken>, P::Output) {
    if mode == Mode::SyntaxOnly {
        walk::collect(crate::ast::read(context), &mut syntax);
        let mut projection = syntax.into_projection();
        projection.begin_tokens();
        for (index, &token) in tokens.iter().enumerate() {
            // Only binding can distinguish the builtin undefined from a local.
            projection.token(index, token, false);
        }
        return (Vec::new(), projection.finish());
    }

    let (occurrences, mut syntax) = {
        let binding = swc_next_ecma_semantic::analyze(context, AnalyzeOptions::default()).semantic;
        let ast = crate::ast::read(binding.ctx());
        let mut passes = (
            semantic::Analysis::new(ast, binding.semantic(), builtins),
            syntax,
        );
        walk::collect(ast, &mut passes);
        let (analysis, syntax) = passes;
        let syntax = syntax.into_projection();
        // Consume inference state before materializing output. SWC binding data
        // belongs to the parser arena and remains alive with that arena.
        (analysis.into_occurrences(), syntax)
    };
    let mut occurrences = semantic::OccurrenceCursor::new(occurrences);
    let mut semantic_tokens = Vec::new();
    syntax.begin_tokens();
    for (index, &token) in tokens.iter().enumerate() {
        let mut builtin_undefined = false;
        if let Some(fact) = occurrences.take_for_token(token) {
            builtin_undefined = fact.provenance == semantic::OccurrenceProvenance::BuiltinUndefined;
            if let Some(token) = semantic::semantic_token(fact) {
                semantic_tokens.push(token);
            }
        }
        syntax.token(index, token, builtin_undefined);
    }
    (semantic_tokens, syntax.finish())
}

/// End AST collection before semantic resolution and token projection, dropping
/// neighbor-token indices and other tables that the emitter no longer needs.
pub(super) trait SyntaxCollector: walk::Pass {
    type Projection: TokenProjection;
    fn into_projection(self) -> Self::Projection;
}

pub(super) trait TokenProjection {
    type Output;

    fn begin_tokens(&mut self) {}
    fn token(&mut self, _index: usize, _token: Token, _builtin_undefined: bool) {}
    fn finish(self) -> Self::Output;
}

impl SyntaxCollector for () {
    type Projection = ();

    fn into_projection(self) -> Self::Projection {}
}

impl TokenProjection for () {
    type Output = ();

    fn finish(self) {}
}
