//! Recovering Lua parser for source tools. No AST, name resolution or decoded literals.
//!
//! [Token](EventKind::Token) events partition the non-whitespace input in source
//! order, including comments. [parse] and [parse_with] request syntax only.
//! [parse_with_options] can also report postfix [reduction] events for
//! resolving names, scopes and values. [collect] retains both streams for
//! replay. No tree or resolved bindings are needed to parse the file.
//!
//! The grammar targets highlighting. It does not validate jump targets,
//! assignment legality, constant writes, vararg placement or escape values.
//! An unterminated long bracket can resynchronize at a line beginning with
//! an apparent statement. A real closing delimiter always takes priority.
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

/// The dialect used for contextual keywords, declarations and library names.
/// The parser recovers across versions for highlighting and does not enforce
/// every syntactic restriction of a particular interpreter.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum LuaVersion {
    Lua51,
    Lua52,
    Lua53,
    Lua54,
    /// Lua 5.5 with contextual `global`, prefix attributes and named varargs.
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

/// Parse with the default Lua 5.5 dialect, rejecting oversized input before emission.
pub fn parse(source: &str, mut emit: impl FnMut(Event)) -> Result<(), SourceTooLarge> {
    parse_with(source, &mut emit)
}

/// Deliver syntax for Lua 5.5 to a custom consumer.
pub fn parse_with(source: &str, sink: &mut (impl Sink + ?Sized)) -> Result<(), SourceTooLarge> {
    parse_with_options(source, ParseOptions::default(), sink)
}

/// Select the dialect and whether to report additional grammar facts.
#[derive(Clone, Copy, Debug, Default)]
pub struct ParseOptions {
    pub version: LuaVersion,
    pub reductions: bool,
}

/// Deliver batches at top-level statement boundaries. Temporary space is
/// bounded by a small batch plus the largest top-level statement. A failed
/// declaration retains its syntax but cannot introduce a binding.
/// Oversized input fails before the first callback.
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

    /// Receive a contiguous run up to the next reduction or batch boundary.
    /// A run can be empty. A token and its trailing comments stay together.
    /// The default forwards each event to [Self::event] or [Self::comment].
    /// An override takes responsibility for the entire run.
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

    /// Receive a comment with its surrounding token boundaries. The default
    /// forwards the usual token event. Override this to group comments without
    /// tracking the position of every token.
    ///
    /// `previous_end` is the end of the previous token (including comments)
    /// or zero at the start of the file. `last` ends a run of comment tokens,
    /// even when the next token is EOF. Whitespace does not break a run.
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
