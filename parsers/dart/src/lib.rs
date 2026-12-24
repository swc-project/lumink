//! Parse Dart into syntax events for highlighting, including incomplete code.
//!
//! Events cover the source in order, except for whitespace and a leading
//! byte order mark. Group boundaries stay balanced during recovery. Deeply
//! nested input falls back to lexical tokens. Names carry syntactic roles
//! without resolving imports or bindings.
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

pub use lexer::Kind as TokenKind;
pub use parser::parse_with;

/// Half-open UTF-8 byte offsets in the original input.
pub type Span = std::range::Range<u32>;

/// Read the source spelling at a span returned by the parser.
pub fn span_text(source: &str, span: impl Into<Span>) -> &str {
    let span = span.into();
    &source[span.start as usize..span.end as usize]
}

/// Call `emit` for each event. See [`parse_with`] for input limits.
pub fn parse(source: &str, mut emit: impl FnMut(Event)) {
    parse_with(source, &mut emit);
}

/// A synchronous consumer. Closures can also be sinks.
pub trait Sink {
    /// Estimated number of source tokens, excluding structural events.
    /// Splitting and joining operators can change the final count.
    fn reserve(&mut self, _tokens: usize) {}

    /// Return `false` to skip zero-width events, including missing tokens
    /// and group boundaries. Errors that span source text are always emitted.
    fn wants_markers(&self) -> bool {
        true
    }

    /// Receive a comment in source order. By default it goes through [`Self::event`].
    fn comment(&mut self, comment: Comment) {
        self.event(comment.into());
    }

    /// Receive a token when the parser retains its lexical classification.
    /// `assigned` overrides the default event kind in a grammatical context.
    /// Markers and parser-resolved operators, even a standalone `>`, can
    /// go directly to [`Self::event`].
    fn token(&mut self, token: TokenKind, span: Span, assigned: Option<EventKind>) {
        self.event(token.event(span, assigned));
    }

    fn event(&mut self, event: Event);
}

impl<F: FnMut(Event)> Sink for F {
    fn event(&mut self, event: Event) {
        self(event);
    }
}

impl TokenKind {
    /// Recover the event that [`Sink::token`] forwards by default.
    #[inline]
    pub fn event(self, span: Span, assigned: Option<EventKind>) -> Event {
        use EventKind as E;
        let kind = assigned.unwrap_or_else(|| match self {
            Self::True | Self::False => E::Boolean,
            Self::Null => E::Null,
            Self::LParen
            | Self::RParen
            | Self::LBracket
            | Self::RBracket
            | Self::LBrace
            | Self::RBrace => E::Bracket,
            Self::Comma | Self::Colon | Self::Semicolon | Self::Dot | Self::At | Self::Hash => {
                E::Delimiter
            }
            Self::Number => E::Number,
            Self::String => E::String,
            Self::Escape => E::Escape,
            Self::Dollar | Self::InterpolationStart | Self::InterpolationEnd => E::Interpolation,
            Self::Error => E::Error,
            word if word.is_keyword() => E::Keyword,
            word if word.is_word() || word == Self::InterpolatedName => E::Name(Role::Value),
            _ => E::Operator,
        });
        Event { kind, span }
    }
}

/// One token or structural boundary. Only boundaries and errors can be empty.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event {
    pub kind: EventKind,
    pub span: Span,
}

/// The scanner distinguishes script tags from line comments for [`Sink::comment`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Comment {
    pub kind: CommentKind,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CommentKind {
    ScriptTag,
    Line,
    DocumentationLine,
    Block,
    DocumentationBlock,
}

impl CommentKind {
    pub fn is_block(self) -> bool {
        matches!(self, Self::Block | Self::DocumentationBlock)
    }
}

impl From<Comment> for Event {
    fn from(comment: Comment) -> Self {
        Self {
            span: comment.span,
            kind: EventKind::Comment {
                documentation: matches!(
                    comment.kind,
                    CommentKind::DocumentationLine | CommentKind::DocumentationBlock
                ),
                block: comment.kind.is_block(),
            },
        }
    }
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

/// The grammatical role of a name before binding. Adjacent roles can
/// share a syntax color while remaining distinct for name resolution.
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
