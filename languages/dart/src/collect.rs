//! Route parser events to the requested projections in a single pass.

use lumink_core::{InvalidOutput, Mode, SemanticToken, SyntaxMode, TokenStreams};

use crate::{parser, semantic, syntax};

pub(super) fn collect(
    source: &str,
    mode: Mode,
    syntax: SyntaxMode,
) -> Result<TokenStreams, InvalidOutput> {
    u32::try_from(source.len()).map_err(|_| InvalidOutput::SourceTooLarge)?;
    if mode == Mode::SemanticOnly {
        let mut bindings = semantic::Bindings::new(source);
        parser::parse_with(source, &mut bindings);
        return Ok(TokenStreams::SemanticOnly {
            semantic: bindings.resolve(),
        });
    }
    match syntax {
        SyntaxMode::Zed => {
            let (zed, semantic) = project(source, mode, syntax::Zed::new(source));
            Ok(TokenStreams::Zed {
                captures: zed.captures,
                semantic,
            })
        }
        SyntaxMode::Vscode => {
            let (vscode, semantic) = project(source, mode, syntax::Vscode::new(source));
            Ok(TokenStreams::Vscode {
                syntax: vscode.finish()?,
                semantic,
            })
        }
    }
}

// Choose the output sink once per document, outside the token loop.
fn project<P: syntax::Projection>(
    source: &str,
    mode: Mode,
    projection: P,
) -> (P, Vec<SemanticToken>) {
    let mut syntax = syntax::Syntax::new(source, projection);
    if mode == Mode::SyntaxOnly {
        parser::parse_with(source, &mut syntax);
        return (syntax.finish(), Vec::new());
    }
    let mut both = Combined {
        syntax: &mut syntax,
        bindings: semantic::Bindings::new(source),
    };
    parser::parse_with(source, &mut both);
    let semantic = both.bindings.resolve();
    (syntax.finish(), semantic)
}

struct Combined<'a, 's, S> {
    syntax: &'s mut S,
    bindings: semantic::Bindings<'a>,
}

impl<S: parser::Sink> parser::Sink for Combined<'_, '_, S> {
    fn reserve(&mut self, tokens: usize) {
        self.syntax.reserve(tokens);
        self.bindings.reserve(tokens);
    }

    fn comment(&mut self, comment: parser::Comment) {
        self.syntax.comment(comment);
        self.bindings.comment(comment);
    }

    fn token(
        &mut self,
        token: parser::TokenKind,
        span: parser::Span,
        assigned: Option<parser::EventKind>,
    ) {
        self.syntax.token(token, span, assigned);
        self.bindings.token(token, span, assigned);
    }

    fn event(&mut self, event: parser::Event) {
        if !event.span.is_empty() {
            self.syntax.event(event);
        }
        self.bindings.event(event);
    }
}
