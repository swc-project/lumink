//! Bind once, collect facts in one composed AST walk, then project real tokens.

use lumink_core::{Mode, SemanticToken, SyntaxMode, TokenStreams};
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{Comment, Span};
use swc_next_ecma_parser::{ParseReturn, Parser, Token, TokenParserConfig};
use swc_next_ecma_semantic::AnalyzeOptions;

use crate::input::Profile;
use crate::{TypeScriptError, recovery, semantic, syntax, vscode, walk};

enum Analysis {
    Lexical(Vec<Comment>),
    Syntax,
    Combined { builtins: bool },
}

pub(super) fn collect_token_streams(
    source: &str,
    profile: Profile,
    builtins: bool,
    mode: Mode,
    syntax: SyntaxMode,
) -> Result<TokenStreams, TypeScriptError> {
    u32::try_from(source.len()).map_err(|_| TypeScriptError::SourceTooLarge)?;
    let allocator = Allocator::default();
    let mut parsed = Parser::init(&allocator, source, profile.options(), TokenParserConfig).parse();
    let aborted = recovery::aborted(&parsed);
    if mode == Mode::SemanticOnly {
        let mut semantic = Vec::new();
        if !aborted {
            let (mut occurrences, ()) = analyze(&parsed, builtins, ());
            for &token in &parsed.tokens {
                occurrences.emit(token, &mut semantic);
            }
        }
        return Ok(TokenStreams::SemanticOnly { semantic });
    }
    let analysis = if aborted {
        Analysis::Lexical(recovery::resume(&allocator, &mut parsed))
    } else if mode == Mode::SyntaxOnly {
        Analysis::Syntax
    } else {
        Analysis::Combined { builtins }
    };
    let ast = crate::ast::read(&parsed.ast);
    let tokens = &parsed.tokens;
    Ok(match syntax {
        SyntaxMode::Zed => {
            let collector = syntax::Collector::new(ast, tokens);
            let (semantic, captures) = collect(&parsed, analysis, collector);
            TokenStreams::Zed { captures, semantic }
        }
        SyntaxMode::Vscode => {
            let collector = vscode::Collector::new(ast, tokens, profile);
            let (semantic, syntax) = collect(&parsed, analysis, collector);
            TokenStreams::Vscode {
                syntax: syntax.map_err(TypeScriptError::Syntax)?,
                semantic,
            }
        }
    })
}

fn collect<P: TokenProjection>(
    parsed: &ParseReturn<'_>,
    analysis: Analysis,
    mut syntax: impl SyntaxCollector<Projection = P>,
) -> (Vec<SemanticToken>, P::Output) {
    let context = &parsed.ast;
    let tokens = &parsed.tokens;
    let mut semantic = Vec::new();
    let output = match analysis {
        Analysis::Lexical(comments) => {
            syntax.lexical_literals(tokens);
            project(syntax.into_projection(), tokens, &comments, |_| false)
        }
        Analysis::Syntax => {
            walk::collect(crate::ast::read(context), &mut syntax);
            let syntax = syntax.into_projection();
            project(syntax, tokens, context.comments(), |_| false)
        }
        Analysis::Combined { builtins } => {
            let (mut occurrences, syntax) = analyze(parsed, builtins, syntax);
            project(syntax, tokens, context.comments(), |token| {
                occurrences.emit(token, &mut semantic)
            })
        }
    };
    (semantic, output)
}

fn analyze<S: SyntaxCollector>(
    parsed: &ParseReturn<'_>,
    builtins: bool,
    syntax: S,
) -> (semantic::OccurrenceCursor, S::Projection) {
    let binding = swc_next_ecma_semantic::analyze(&parsed.ast, AnalyzeOptions::default()).semantic;
    let ast = crate::ast::read(binding.ctx());
    let mut passes = (
        semantic::Analysis::new(ast, binding.semantic(), builtins),
        syntax,
    );
    walk::collect(ast, &mut passes);
    let (analysis, syntax) = passes;
    let syntax = syntax.into_projection();
    let occurrences = semantic::OccurrenceCursor::new(analysis.into_occurrences());
    (occurrences, syntax)
}

fn project<P: TokenProjection>(
    mut syntax: P,
    tokens: &[Token],
    comments: &[Comment],
    emit_semantic: impl FnMut(Token) -> bool,
) -> P::Output {
    let mut cursor = TokenCursor {
        tokens,
        index: 0,
        comments,
        emit_semantic,
    };
    syntax.begin_tokens();
    syntax.tokens(&mut cursor);
    for comment in cursor.comments {
        syntax.comment(comment.span);
    }
    syntax.finish()
}

/// Both projections consume comments and semantic occurrences in parser order.
pub(super) struct TokenCursor<'a, F> {
    tokens: &'a [Token],
    index: usize,
    comments: &'a [Comment],
    emit_semantic: F,
}

impl<F: FnMut(Token) -> bool> TokenCursor<'_, F> {
    pub(super) fn next(
        &mut self,
        syntax: &mut impl TokenProjection,
    ) -> Option<(usize, Token, bool)> {
        let index = self.index;
        let token = *self.tokens.get(index)?;
        self.index += 1;
        while let Some((comment, rest)) = self.comments.split_first()
            && comment.span.start <= token.start()
        {
            syntax.comment(comment.span);
            self.comments = rest;
        }
        Some((index, token, (self.emit_semantic)(token)))
    }
}

/// End AST collection before semantic resolution and token projection, dropping
/// neighbor-token indices and other tables that the emitter no longer needs.
pub(super) trait SyntaxCollector: walk::Pass {
    type Projection;
    fn lexical_literals(&mut self, _tokens: &[Token]) {}
    fn into_projection(self) -> Self::Projection;
}

pub(super) trait TokenProjection {
    type Output;

    fn begin_tokens(&mut self);
    fn comment(&mut self, span: Span);
    fn tokens(&mut self, cursor: &mut TokenCursor<'_, impl FnMut(Token) -> bool>);
    fn finish(self) -> Self::Output;
}

impl SyntaxCollector for () {
    type Projection = ();

    fn into_projection(self) -> Self::Projection {}
}
