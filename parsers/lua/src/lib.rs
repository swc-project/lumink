//! Parse Lua into syntax events for highlighting. [`EventKind::Token`]
//! events cover non-whitespace input in source order, including comments.
//! Recovery preserves tokens even when the program cannot run.
//!
//! Use [`parse_with_options`] for postfix [`reduction`] events or [`collect`]
//! to replay the events later.
//!
//! ```
//! use lumink_parser_lua::{EventKind, Role, TokenKind, parse, span_text};
//! let source = "local function greet(名字) print(名字) end";
//! let mut params = Vec::new();
//! parse(source, |event| {
//!     if event.kind == EventKind::Token(TokenKind::Name, Role::Parameter) {
//!         params.push(span_text(source, event.span));
//!     }
//! }).unwrap();
//! assert_eq!(params, ["名字"]);
//! ```

pub mod doc;
mod lexer;
mod parser;
pub mod reduction;

pub use lexer::TokenKind;
use reduction::Reduction;

/// Half-open UTF-8 byte offsets in the original input.
pub type Span = std::range::Range<u32>;

pub fn span_text(source: &str, span: impl Into<Span>) -> &str {
    let span = span.into();
    &source[span.start as usize..span.end as usize]
}

/// Choose how the parser recognizes contextual keywords and declarations.
/// Error recovery can accept constructs outside the selected dialect.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum LuaVersion {
    Lua51,
    Lua52,
    Lua53,
    Lua54,
    /// Recognizes contextual `global`, prefix attributes, and named varargs.
    #[default]
    Lua55,
    /// LuaJIT literals and labels, plus extensions such as short functions,
    /// safe access and compound assignments.
    LuaJit,
}

impl LuaVersion {
    /// The supported language modes, in release order for standard Lua.
    pub const ALL: [Self; 6] = [
        Self::Lua51,
        Self::Lua52,
        Self::Lua53,
        Self::Lua54,
        Self::Lua55,
        Self::LuaJit,
    ];
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SourceTooLarge;

impl std::fmt::Display for SourceTooLarge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("source exceeds the Lua parser's byte range")
    }
}

impl std::error::Error for SourceTooLarge {}

/// Emit syntax events for the default dialect. Oversized input fails
/// before the first callback.
pub fn parse(source: &str, mut emit: impl FnMut(Event)) -> Result<(), SourceTooLarge> {
    parse_with(source, &mut emit)
}

/// Send syntax events for the default dialect to a [`Sink`].
pub fn parse_with(source: &str, sink: &mut (impl Sink + ?Sized)) -> Result<(), SourceTooLarge> {
    parse_with_options(source, ParseOptions::default(), sink)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ParseOptions {
    pub version: LuaVersion,
    pub reductions: bool,
}

/// Deliver batches at top-level statement boundaries. Temporary storage
/// depends on the largest statement. A failed declaration retains its
/// syntax but introduces no binding. Oversized input fails before emission.
pub fn parse_with_options(
    source: &str,
    options: ParseOptions,
    sink: &mut (impl Sink + ?Sized),
) -> Result<(), SourceTooLarge> {
    parser::run(source, options, |output| {
        // A syntax batch is a single contiguous run with no reduction boundaries.
        if options.reductions {
            output.replay(sink);
        } else {
            sink.events(&output.events);
        }
        output.events.clear();
        output.reductions.clear();
    })
    .map(drop)
}

/// Keep a complete file for inspection or replay without another parse.
pub fn collect(source: &str, options: ParseOptions) -> Result<Output, SourceTooLarge> {
    parser::run(source, options, |_| {})
}

/// Syntax events and optional postfix reductions for one file.
#[derive(Default, Debug)]
pub struct Output {
    events: Vec<Event>,
    // Exclusive syntax event index at the time of each reduction. A name
    // can have trailing comments before its value is consumed.
    reductions: Vec<(usize, Reduction)>,
}

impl Output {
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    pub fn reductions(&self) -> impl ExactSizeIterator<Item = Reduction> + '_ {
        self.reductions.iter().map(|&(_, step)| step)
    }

    /// Replay both streams in grammar order, including interleaved comments.
    pub fn replay(&self, sink: &mut (impl Sink + ?Sized)) {
        let mut cursor = 0;
        for &(end, reduction) in &self.reductions {
            sink.events(&self.events[cursor..end]);
            cursor = end;
            sink.reduction(reduction);
        }
        sink.events(&self.events[cursor..]);
    }
}

// Only comments need adjacent spans. Keep these lookups out of the
// token loop, which can run for as little as one event per reduction.
#[inline(never)]
fn deliver_comment(
    events: &[Event],
    i: usize,
    kind: TokenKind,
    span: Span,
    sink: &mut (impl Sink + ?Sized),
) {
    // A comment is always attached to its preceding physical token.
    // An unfinished literal marker has that token's same span.
    let previous = if i == 0 { 0 } else { events[i - 1].span.end };
    let mut next = i + 1;
    if matches!(
        events.get(next),
        Some(Event {
            kind: EventKind::Error(Error::UnfinishedLiteral),
            ..
        })
    ) {
        next += 1;
    }
    let last = !matches!(
        events.get(next),
        Some(Event {
            kind: EventKind::Token(TokenKind::Comment | TokenKind::LongComment, _),
            ..
        })
    );
    sink.comment(kind, span, previous, last);
}

/// Receive syntax events and, when requested, completed grammar facts.
pub trait Sink {
    fn event(&mut self, event: Event);

    /// A batch ends at a reduction or statement boundary and can be empty.
    /// Tokens stay with their trailing comments. Overriding this method
    /// replaces the default dispatch to [`Self::event`] and [`Self::comment`].
    #[inline(always)]
    fn events(&mut self, events: &[Event]) {
        for (offset, &event) in events.iter().enumerate() {
            match event.kind {
                EventKind::Token(kind @ (TokenKind::Comment | TokenKind::LongComment), _) => {
                    deliver_comment(events, offset, kind, event.span, self);
                }
                _ => self.event(event),
            }
        }
    }

    fn reduction(&mut self, _reduction: Reduction) {}

    /// Override this method to group comments. `previous_end` is the end of
    /// the preceding token, including comments, or zero at the start of the
    /// file. `last` marks the final comment before a non-comment token or
    /// the end of the file. Whitespace does not break a group.
    #[inline]
    fn comment(&mut self, kind: TokenKind, span: Span, _previous_end: u32, _last: bool) {
        self.event(Event {
            kind: EventKind::Token(kind, Role::Plain),
            span,
            recovered: false,
        });
    }
}

impl<F: FnMut(Event)> Sink for F {
    #[inline]
    fn event(&mut self, event: Event) {
        self(event);
    }

    // A plain callback receives comment tokens verbatim. It needs no
    // lookups for neighboring spans or the end of a comment group.
    #[inline]
    fn events(&mut self, events: &[Event]) {
        events.iter().copied().for_each(self);
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event {
    pub kind: EventKind,
    pub span: Span,
    /// A name from a damaged production. Its role is still useful for
    /// coloring, but it does not participate in the reduction stream.
    pub recovered: bool,
}

/// The role of this token in its immediate grammar production.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    Plain,
    Variable,
    Callee,
    Local,
    LocalFunction,
    Global,
    GlobalFunction,
    Parameter,
    /// A bar or empty bar pair delimiting short-function parameters.
    ParameterDelimiter,
    LoopVariable,
    Function,
    Field,
    FieldCallee,
    FieldFunction,
    Method,
    MethodFunction,
    TableKey,
    Constructor,
    Attribute,
    Label,
    Goto,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Region {
    Header,
    Label,
    Attribute,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Unexpected,
    Missing(TokenKind),
    MissingExpression,
    UnfinishedLiteral,
    /// Emit lexical tokens up to a statement boundary, then restart at file scope.
    NestingLimit,
}

/// Syntax shared by all consumers. Regions provide the enclosing spans
/// needed by scope-based projections without resolving any names.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventKind {
    Token(TokenKind, Role),
    RegionStart(Region),
    RegionEnd(Region),
    Parameters,
    Error(Error),
}
