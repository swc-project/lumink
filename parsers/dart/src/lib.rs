//! Parse Dart into source-ordered events for highlighting.
//!
//! The scanner links matching delimiters in a flat token buffer. The parser
//! uses those links for local lookahead and reports roles directly to a sink.
//! It does not build a tree, resolve imports, or validate expressions.
//!
//! Events cover the original source except whitespace and a leading BOM.
//! Structural events are empty and balanced even during recovery. At 96 nested
//! constructs the parser falls back to lexical events for the deeper region.
//!
//! ```
//! use lumink_parser_dart::{parse, span_text, EventKind, Role, Binding};
//!
//! let source = "int square(int x) => x * x;";
//! parse(source, |event| {
//!     if event.kind == EventKind::Name(Role::Declaration(Binding::Function)) {
//!         assert_eq!(span_text(source, event.span), "square");
//!     }
//! });
//! ```

#![forbid(unsafe_code)]

mod lexer;
mod parser;

pub use parser::parse_with;

/// Half-open UTF-8 byte offsets in the original input.
pub type Span = std::range::Range<u32>;

/// Read the source spelling at a span returned by the parser.
pub fn span_text(source: &str, span: impl Into<Span>) -> &str {
    let span = span.into();
    &source[span.start as usize..span.end as usize]
}

/// Parse a compilation unit, calling `emit` in source order.
///
/// # Panics
///
/// Panics before emitting any events if the input exceeds [`u32::MAX`] bytes.
pub fn parse(source: &str, mut emit: impl FnMut(Event)) {
    parse_with(source, &mut emit);
}

/// A synchronous consumer. Closures can also be sinks.
pub trait Sink {
    /// Estimated number of source tokens, excluding structural events.
    /// Splitting and joining operators can change the final count.
    fn reserve(&mut self, _tokens: usize) {}

    /// Return false to receive only non-empty spans. Group boundaries and
    /// missing tokens have no text. Source-backed errors are always emitted.
    fn wants_markers(&self) -> bool {
        true
    }

    fn event(&mut self, event: Event);
}

impl<F: FnMut(Event)> Sink for F {
    fn event(&mut self, event: Event) {
        self(event);
    }
}

/// One token or structural boundary. Only boundaries and errors can be empty.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event {
    pub kind: EventKind,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventKind {
    Begin(Group),
    End(Group),
    Name(Role),
    Keyword,
    Boolean,
    Null,
    Number,
    /// Includes delimiters, excludes escapes and interpolations.
    String,
    Escape,
    Interpolation,
    Comment {
        documentation: bool,
        block: bool,
    },
    Operator,
    Bracket,
    Delimiter,
    /// Unexpected source text, missing delimiter or depth limit.
    Error,
}

/// Syntactic regions. Lexical scopes are a subset of these.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Group {
    /// A library, import, export or part directive, excluding its semicolon.
    Directive,
    /// The type declaration that owns the following members.
    TypeBody(Binding),
    /// A variable list or formal with an explicit, unprefixed nominal type.
    TypedDeclaration,
    PrimaryBody,
    Function,
    FunctionFormal,
    Block,
    Parameters,
    Arguments,
    FunctionType,
    RecordType,
    TypeParameters,
    TypeArguments,
    Record,
    Parentheses,
    Collection,
    Interpolation,
    Pattern,
    Switch,
    Case,
    Condition,
    Loop,
    Alias,
}

/// The syntactic role of a name, before binding.
///
/// Keep roles with the same syntax projection together. This lets the
/// highlighter handle adjacent cases as a range while the binder retains
/// the distinction between a field target and an ordinary value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    Declaration(Binding),
    Type,
    /// The unprefixed base type after `extends` in a class header.
    Superclass,
    Value,
    /// An unqualified field on the left of a constructor initializer.
    InitializerField,
    Call,
    Method,
    Property,
    ThisMember,
    /// The selector in a redirect such as `this.named()` or `= C<T>.named`.
    ConstructorTarget,
    /// Named argument or record field.
    Label,
    /// A named field matched by an object or record pattern.
    PatternField,
    /// The target of a break or continue statement.
    JumpTarget,
    Annotation,
    /// A name following a dot in metadata, never an unqualified reference.
    AnnotationMember,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Binding {
    Class,
    Mixin,
    Enum,
    Extension,
    TypeAlias,
    TypeParameter,
    EnumMember,
    /// The repeated type name in a constructor declaration, including `C` in `C.named`.
    ConstructorType,
    /// A constructor's own name, including concise declarations like `new named()`.
    Constructor,
    Accessor,
    Operator,
    Function,
    Method,
    Parameter,
    /// A constructor parameter forwarded with `super.name`.
    SuperParameter,
    Field {
        readonly: bool,
    },
    Variable {
        readonly: bool,
    },
    Import,
    Label,
}
