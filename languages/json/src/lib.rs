//! Recovering JSON and JSONC highlighting in original UTF-8 coordinates.

mod vscode;
mod zed;

use lumink_core::{
    ByteRange, InvalidOutput, Language, LanguageMetadata, Legend, Mode, SemanticToken, TokenStreams,
};
use swc_next_json_parser::{
    Error, ErrorKind, Event, EventKind, ParseOptions, Sink, Span, parse_with,
};

/// JSON syntax highlighting.
#[derive(Clone, Copy, Debug, Default)]
pub struct Json;

/// JSON with line comments, block comments and trailing commas.
#[derive(Clone, Copy, Debug, Default)]
pub struct Jsonc;

macro_rules! language {
    ($name:ident, $id:literal, $options:expr) => {
        impl Language for $name {
            type Error = InvalidOutput;

            fn metadata(&self) -> &'static LanguageMetadata {
                static META: LanguageMetadata = LanguageMetadata::new(
                    $id,
                    zed::CAPTURE_NAMES,
                    Legend {
                        token_types: &[],
                        token_modifiers: &[],
                    },
                    &[Mode::SyntaxOnly, Mode::Combined],
                );
                &META
            }

            fn collect_tokens(
                &mut self,
                source: &str,
                mode: Mode,
            ) -> Result<TokenStreams, InvalidOutput> {
                collect(source, mode, $options, zed::Collector::new(source))
            }

            fn collect_vscode_tokens(
                &mut self,
                source: &str,
                mode: Mode,
            ) -> Option<Result<TokenStreams, InvalidOutput>> {
                Some(collect(
                    source,
                    mode,
                    $options,
                    vscode::Collector::new(source, $options.allow_comments),
                ))
            }

            fn collect_semantic_tokens(
                &mut self,
                _: &str,
            ) -> Result<Vec<SemanticToken>, InvalidOutput> {
                Ok(Vec::new())
            }
        }
    };
}

language!(Json, "json", ParseOptions::JSON);
language!(Jsonc, "jsonc", ParseOptions::JSONC);

struct Escape {
    range: ByteRange,
    valid: bool,
}

trait Projection {
    fn token(&mut self, kind: EventKind, range: ByteRange, escapes: &[Escape], terminated: bool);
    fn finish(self) -> Result<TokenStreams, InvalidOutput>;
}

/// The parser reports escapes before the enclosing string. Reuse one buffer
/// across strings so each projection can emit parents before their children.
struct Events<P> {
    projection: P,
    escapes: Vec<Escape>,
    unterminated: bool,
}

impl<P: Projection> Sink for Events<P> {
    fn escape(&mut self, range: Span, valid: bool) {
        self.escapes.push(Escape { range, valid });
    }

    fn error(&mut self, error: Error) -> Result<(), Error> {
        if matches!(
            error.kind,
            ErrorKind::UnterminatedString | ErrorKind::UnterminatedComment
        ) {
            self.unterminated = true;
        }
        Ok(())
    }

    fn event(&mut self, event: Event) {
        self.projection
            .token(event.kind, event.span, &self.escapes, !self.unterminated);
        self.escapes.clear();
        self.unterminated = false;
    }
}

fn collect(
    source: &str,
    mode: Mode,
    options: ParseOptions,
    projection: impl Projection,
) -> Result<TokenStreams, InvalidOutput> {
    if mode == Mode::SemanticOnly {
        return Err(InvalidOutput::UnsupportedMode(mode));
    }
    let mut events = Events {
        projection,
        escapes: Vec::new(),
        unterminated: false,
    };
    // The sink recovers from every syntax error. The source length check
    // happens before the parser invokes the sink.
    parse_with(source, options, &mut events).map_err(|error| {
        debug_assert_eq!(error.kind, ErrorKind::SourceTooLarge);
        InvalidOutput::SourceTooLarge
    })?;
    events.projection.finish()
}
