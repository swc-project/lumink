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
            let mut zed = syntax::Zed::default();
            let semantic = project(source, mode, &mut zed);
            Ok(TokenStreams::Zed {
                captures: zed.0,
                semantic,
            })
        }
        SyntaxMode::Vscode => {
            let mut vscode = syntax::Vscode::new(source);
            let semantic = project(source, mode, &mut vscode);
            Ok(TokenStreams::Vscode {
                syntax: vscode.finish(source)?,
                semantic,
            })
        }
    }
}

// Choose the output sink once per document, outside the token loop.
fn project(source: &str, mode: Mode, syntax: &mut impl parser::Sink) -> Vec<SemanticToken> {
    if mode == Mode::SyntaxOnly {
        parser::parse_with(source, syntax);
        return Vec::new();
    }
    let mut both = Combined {
        syntax,
        bindings: semantic::Bindings::new(source),
    };
    parser::parse_with(source, &mut both);
    both.bindings.resolve()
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

    fn event(&mut self, event: parser::Event) {
        if !event.span.is_empty() {
            self.syntax.event(event);
        }
        self.bindings.event(event);
    }
}
