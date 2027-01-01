//! Scala uses the same expression grammar inside a string splice and outside.
//! Keep the string itself, its text segments and its substitutions separate so
//! each projection can choose where its enclosing scope starts and ends.

mod literals;
mod names;
mod scan;
mod vscode;
mod zed;

use crate::projection::{Scopes, Sink};
use scan::scan;
use vscode::vscode;
use zed::zed;

crate::languages! {
    /// Scala 2 and 3 syntax, including Scala scripts and the Scala portion of sbt.
    ///
    /// Declarations and calls use the surrounding tokens. This scanner does not
    /// resolve names, parse XML literals or check indentation.
    struct Scala => "scala";
}

crate::captures! {
    Keyword => "keyword",
    Modifier => "keyword.modifier",
    Def => "keyword.function",
    Return => "keyword.return",
    Label => "label",
    Namespace => "namespace",
    Type => "type",
    TypeDefinition => "type.definition",
    Enum => "enum",
    Attribute => "attribute",
    Function => "function",
    Method => "function.method",
    Constructor => "constructor",
    Variable => "variable",
    This => "variable.special",
    Property => "property",
    Parameter => "parameter",
    Operator => "operator",
    Boolean => "boolean",
    Constant => "constant",
    Number => "number",
    String => "string",
    Special => "punctuation.special",
    None => "none",
    Bracket => "punctuation.bracket",
    Delimiter => "punctuation.delimiter",
    Comment => "comment",
}

fn root(_: Scala) -> Scopes {
    &["source.scala"]
}

#[derive(Clone, Copy)]
enum Declaration {
    Class,
    Enum,
    PackageObject,
    Alias,
    Function,
    Given,
    Val,
    Var,
}

#[derive(Clone, Copy)]
enum Path {
    Package,
    Import,
    Export,
}

#[derive(Clone, Copy)]
enum Rename {
    From,
    To,
}

#[derive(Clone, Copy)]
enum Operator {
    General,
    Logical,
    Comparison,
    Arithmetic,
}

#[derive(Clone, Copy)]
enum Part {
    Declaration(Declaration),
    Name(Declaration),
    Field(Declaration),
    SymbolicMethod,
    Type,
    TypeName,
    BareBracket,
    Method,
    Function,
    Constructor,
    Parameter,
    ClassParameter,
    ParameterColon,
    Wildcard,
    Property,
    This,
    Super,
    TypeOf,
    Attribute,
    DeclarationModifier,
    Access,
    Modifier,
    Inline,
    DeclarationWord,
    New,
    Control,
    CaseArm,
    Exception,
    Return,
    Throw,
    EndMarker,
    End,
    EndName(bool),
    EndFlow,
    Path(Path),
    PathKeyword(Path),
    PathName(Path, bool),
    Renamed(Path, Rename, bool),
    RenameArrow,
    PathDot(Path),
    ImportGiven,
    Selector(Path),
    Namespace,
    Operator(Operator),
    Infix,
    SymbolicOperator,
    Bracket,
    EmptyArguments,
    BraceOpen,
    StagedBrace,
    BraceClose,
    Delimiter,
    Boolean,
    Null,
    Number,
    NumberBody,
    String,
    Interpolator,
    Text { triple: bool, interpolated: bool },
    QuoteOpen,
    QuoteClose,
    Escape,
    InvalidEscape,
    EscapedDollar,
    Template,
    TemplateOpen,
    TemplateClose,
    Embedded,
    Dollar,
    Substitution,
    Character,
    CharacterOpen,
    CharacterClose,
    Staging,
    Symbol,
    SymbolOpen,
    Shebang,
    ShebangBody,
    CommentIndent,
    LineComment,
    BlockComment { nested: bool, doc: bool },
    EmptyComment,
    CommentMarker,
    DocTag,
    DocParameter,
    DocType,
    Directive,
    DirectiveKey,
    DirectiveValue,
    InterpolatedThis,
}

/// Scan borrowed source without building an intermediate token sequence.
struct Scanner<'a, S> {
    source: &'a str,
    bytes: &'a [u8],
    sink: &'a mut S,
    cursor: usize,
}

// Limit recursive descent through nested groups and string splices. Deeper
// syntax still advances, but stops acquiring more context.
const MAX_DEPTH: u8 = 48;

impl<S: Sink<Part>> Scanner<'_, S> {
    fn consume(&mut self, part: Part, end: usize) {
        self.sink.token(part, self.cursor..end);
        self.cursor = end;
    }
}
