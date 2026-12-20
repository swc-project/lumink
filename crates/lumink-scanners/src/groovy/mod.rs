//! Groovy and the Groovy DSLs used by Gradle and Jenkins.

mod declarations;
mod scan;
mod strings;
mod vscode;
mod zed;

use crate::projection::Sink;
use vscode::{root, vscode};
use zed::zed;

crate::languages! {
    /// Groovy scripts, Gradle build scripts and Jenkins pipelines.
    ///
    /// Recognizes common declarations, calls with or without parentheses, closures
    /// and interpolation. A lightweight expression context disambiguates division
    /// from slashy strings. Ambiguous command chains are handled heuristically.
    struct Groovy => "groovy";
}

crate::captures! {
    Keyword => "keyword",
    Boolean => "boolean",
    Constant => "constant",
    Special => "variable.special",
    Type => "type",
    Comment => "comment",
    Doc => "comment.doc",
    String => "string",
    Escape => "string.escape",
    Symbol => "string.special.symbol",
    Regex => "string.regex",
    Bracket => "punctuation.bracket",
    Delimiter => "punctuation.delimiter",
    Number => "number",
    Variable => "variable",
    Operator => "operator",
    Function => "function",
    Attribute => "attribute",
}

fn scan(_: Groovy, source: &str, sink: &mut impl Sink<Part>) {
    Scanner {
        source,
        bytes: source.as_bytes(),
        at: 0,
        depth: 0,
        embedded: false,
        sink,
    }
    .region(Region::Script);
}

struct Scanner<'a, S> {
    source: &'a str,
    bytes: &'a [u8],
    at: usize,
    depth: u8,
    embedded: bool,
    sink: &'a mut S,
}

#[derive(Clone, Copy)]
struct Part {
    role: Role,
    // TextMate treats the expression in a GString as one embedded region.
    embedded: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Region {
    Script,
    Class,
    Block,
    Group,
    Call,
    Arguments,
    List,
    Initializer,
    CaseValue,
    DefaultValue,
    Interpolation,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Quote {
    Single,
    Double,
    TripleSingle,
    TripleDouble,
    Slashy,
    DollarSlashy,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Shebang,
    LineComment,
    BlockComment,
    DocComment,
    CommentMark,
    Package,
    Import,
    PackageWord,
    ImportWord,
    StaticImport,
    PackagePath,
    ImportPath,
    PathDot,
    Terminator,
    Annotation,
    AnnotationHead,
    AnnotationName,
    AnnotationArguments,
    AnnotationOpen,
    AnnotationClose,
    Class,
    ClassIdentifier,
    ClassWord,
    ClassName,
    ClassBody,
    ClassEnd,
    Inheritance,
    Interfaces,
    Extends,
    Implements,
    ParentType,
    Method,
    ReturnType,
    Signature,
    MethodName,
    MethodBody,
    Parameters,
    Parameter,
    ParameterName,
    ParameterDefault,
    ClosureParameters,
    ClosureParameter,
    Arrow,
    Definition,
    DefinedName,
    DefinedConstant,
    Modifier,
    Access,
    Static,
    Final,
    Primitive,
    Object,
    Type,
    Generic,
    GenericName,
    Def,
    Control,
    Case,
    CaseEnd,
    Exception,
    Assert,
    Assertion,
    New,
    Throws,
    Keyword,
    Boolean,
    Null,
    This,
    Super,
    Number,
    Constant,
    Identifier,
    Binding,
    Call,
    CallName,
    CallOpen,
    CallClose,
    CallComma,
    Command,
    Print,
    Test,
    List,
    ListOpen,
    ListClose,
    ListComma,
    Key,
    KeyColon,
    String(Quote),
    StringOpen,
    StringClose,
    SlashOpen,
    SlashClose,
    DollarSlashOpen,
    DollarSlashClose,
    Escape,
    RegexEscape,
    ShortReference,
    ReferenceConstant,
    Dollar,
    Dereference,
    Interpolation,
    EmbeddedDelimiter,
    Bracket,
    Brace,
    Comma,
    Dot,
    Assignment,
    Arithmetic,
    Comparison,
    Logic,
    Increment,
    Shift,
    Navigation,
    SafeNavigation,
    Elvis,
    Range,
    SpreadMap,
    SpreadStar,
    SpreadDot,
    Match,
    Find,
    Cast,
    In,
    InstanceOf,
    Question,
    Colon,
    Ternary,
    Operator,
    Ignored,
    Separator,
    PlainAssignment,
}

impl<S: Sink<Part>> Scanner<'_, S> {
    #[inline]
    fn token(&mut self, role: Role, start: usize, end: usize) {
        self.sink.token(
            Part {
                role,
                embedded: self.embedded,
            },
            start..end,
        );
    }

    #[inline]
    fn take(&mut self, role: Role, end: usize) {
        self.token(role, self.at, end);
        self.at = end;
    }

    #[inline]
    fn open(&mut self, role: Role) {
        self.sink.open(
            Part {
                role,
                embedded: self.embedded,
            },
            self.at,
        );
    }

    #[inline]
    fn close(&mut self) {
        self.sink.close(self.at);
    }

    fn byte(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn spaces(&self, at: usize) -> usize {
        at + crate::ascii::skip_spaces(&self.bytes[at..])
    }

    fn word_end(&self, at: usize) -> usize {
        crate::code::ident_end(self.source, at, b"$")
    }
}
