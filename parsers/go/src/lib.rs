//! Parse Go source into events without building an abstract syntax tree.
//!
//! [`parse`] accepts a closure and [`parse_with`] accepts a custom [`Sink`].
//! Both deliver physical tokens in source order. Incomplete declarations
//! and statements retain lexical highlighting. Recovery emits a zero-width
//! [`EventKind::Error`] marker and resumes at a grammar boundary.
//!
//! This parser targets highlighting while editing. It does not enforce
//! assignability, argument counts or every restriction on declarations.
//! An absence of errors does not imply that Go will accept the source.
//!
//! [`collect`] retains token kinds and optional [`reduction`] events for
//! consumers that need to resolve names or replay expressions. The parser
//! never resolves identifiers or reads other files.
//!
//! Grammar references include the [Go specification](https://go.dev/ref/spec)
//! and [Go parser](https://go.dev/src/go/parser/parser.go), particularly
//! primary expressions, type specifications and index or instance syntax.

mod lexer;
mod parser;
pub mod reduction;
pub mod token;

use reduction::{Reduction, Section};
use token::{LitKind as L, Operator as O, TokenGroup as K};

/// A half-open range of UTF-8 byte offsets in the original Go source.
pub type Span = std::range::Range<u32>;

/// Get the original spelling of a token or a gap between events.
pub fn span_text(source: &str, span: impl Into<Span>) -> &str {
    let span = span.into();
    &source[span.start as usize..span.end as usize]
}

/// A source-ordered Go syntax event. Physical tokens have disjoint nonempty
/// spans. Whitespace, a leading BOM and implicit semicolons produce no events.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event {
    pub kind: EventKind,
    pub span: Span,
}

/// Identifier roles are syntactic. Resolving a call as a conversion or a
/// builtin requires binding information from the consumer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventKind {
    Ident(NameRole),
    Keyword,
    Operator,
    Punctuation,
    Integer,
    Float,
    Imaginary,
    Rune,
    String,
    ImportPath,
    Comment,
    /// An unrecognized character, with its original byte range.
    Invalid,
    /// Zero-width marker for a region that needed recovery.
    Error,
}

/// Receives the events of one file in source order.
pub trait Sink {
    fn event(&mut self, event: Event);
}

impl<F: FnMut(Event)> Sink for F {
    fn event(&mut self, event: Event) {
        self(event);
    }
}

/// Parse Go source with a callback. See [parse_with] for recovery behavior.
///
/// ~~~
/// use lumink_parser_go::{EventKind, NameRole, parse, span_text};
/// let source = "package p\nfunc 问候() {}";
/// let mut functions = Vec::new();
/// parse(source, |event| {
///     if event.kind == EventKind::Ident(NameRole::Function) {
///         functions.push(span_text(source, event.span));
///     }
/// }).unwrap();
/// assert_eq!(functions, ["问候"]);
/// ~~~
pub fn parse(source: &str, mut emit: impl FnMut(Event)) -> Result<(), ParseError> {
    parse_with(source, &mut emit)
}

/// Parse a single Go file. The parser scans the input before delivering
/// tokens in declaration order. Malformed literals and unclosed comments
/// recover within a line when no closing delimiter can be found. Recursive
/// productions are bounded at 80 levels.
pub fn parse_with(source: &str, sink: &mut (impl Sink + ?Sized)) -> Result<(), ParseError> {
    parser::run::<false, _>(source, sink).map(drop)
}

macro_rules! name_roles {
    ($($role:ident),+ $(,)?) => {
        /// The grammatical use of an identifier, before name resolution.
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        #[repr(u8)]
        pub enum NameRole { $($role),+ }

        impl NameRole {
            /// All roles in discriminant order for building projection tables.
            pub const ALL: &[Self] = &[$(Self::$role),+];
        }
    };
}

name_roles! {
    Variable,
    Package,
    Import,
    BlankImport,
    Type,
    Qualifier,
    TypeDefinition,
    TypeParameter,
    Function,
    Method,
    InterfaceMethod,
    Receiver,
    Parameter,
    Field,
    Constant,
    Assignment,
    Property,
    Key,
    Call,
    MethodCall,
    Label,
}

/// An index into [`Output::tokens`]. Implicit semicolons have no token ID.
pub type TokenId = u32;

/// A name that can denote a type after binding resolution, for example
/// the argument of `new(T)` when `new` still names the builtin function.
#[derive(Clone, Copy, Debug)]
pub struct TypeCandidate {
    pub id: TokenId,
    pub role: NameRole,
    pub root: TokenId,
    pub builtin: Option<TokenId>,
}

/// A physical token with its original spelling and possible grammatical roles.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Token {
    pub span: Span,
    pub kind: token::TokenKind,
    /// The immediate use of the name, as reported by [`parse`].
    pub role: Option<NameRole>,
    /// The role of the underlying operand. For example, `x.f = v` assigns to
    /// a property, and `F[T](x)` may be a conversion to an instantiated type.
    pub structural_role: Option<NameRole>,
    /// Only the lexical category is available in a skipped region.
    pub recovered: bool,
}

impl Token {
    /// Convert this token to the event received by a [`Sink`].
    pub fn event(&self) -> Event {
        let kind = match self.kind.group() {
            K::Invalid => EventKind::Invalid,
            K::Comment => EventKind::Comment,
            K::Keyword(_) => EventKind::Keyword,
            K::Operator(
                O::Comma
                | O::Semicolon
                | O::Dot
                | O::Colon
                | O::BracketLeft
                | O::BracketRight
                | O::BraceLeft
                | O::BraceRight
                | O::ParenLeft
                | O::ParenRight,
            ) => EventKind::Punctuation,
            K::Operator(_) => EventKind::Operator,
            K::Literal(L::Ident) => EventKind::Ident(self.role.unwrap_or(NameRole::Variable)),
            K::Literal(L::Integer) => EventKind::Integer,
            K::Literal(L::Float) => EventKind::Float,
            K::Literal(L::Imag) => EventKind::Imaginary,
            K::Literal(L::Rune) => EventKind::Rune,
            K::Literal(L::String) if self.role == Some(NameRole::Import) => EventKind::ImportPath,
            K::Literal(L::String) => EventKind::String,
        };
        Event {
            kind,
            span: self.span,
        }
    }
}

/// Controls the extra events retained by [`collect`].
#[derive(Clone, Copy, Debug, Default)]
pub struct ParseOptions {
    /// Record declarations, scope changes, expression reductions and type candidates.
    pub reductions: bool,
}

/// Buffered syntax and optional reductions for one file.
#[derive(Default, Debug)]
pub struct Output {
    pub tokens: Vec<Token>,
    pub type_candidates: Vec<TypeCandidate>,
    reductions: Vec<Reduction>,
    // One exclusive end offset per section, including empty ones.
    sections: Vec<(Section, usize)>,
    /// First recovery offset in bytes. Reductions from the failed production
    /// have been discarded. Complete productions are still safe to replay.
    pub error: Option<u32>,
}

impl Output {
    /// Iterate over complete top-level sections in source order. The slice
    /// contains that section's postfix events, including nested statements.
    /// Package and import clauses have no operands. With reductions disabled
    /// this iterator is empty.
    pub fn sections(&self) -> impl Iterator<Item = (Section, &[Reduction])> {
        self.sections.iter().scan(0, |start, &(section, end)| {
            let events = &self.reductions[*start..end];
            *start = end;
            Some((section, events))
        })
    }
}

/// Parse into a buffer instead of delivering events to a callback.
pub fn collect(source: &str, options: ParseOptions) -> Result<Output, ParseError> {
    if options.reductions {
        parser::run::<true, _>(source, &mut |_| {})
    } else {
        parser::run::<false, _>(source, &mut |_| {})
    }
}

/// Fatal input errors. Recoverable syntax errors are [`EventKind::Error`] events.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ParseError {
    SourceTooLarge,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SourceTooLarge => f.write_str("Go source exceeds the UTF-8 byte range"),
        }
    }
}

impl std::error::Error for ParseError {}

#[cfg(test)]
mod tests;
