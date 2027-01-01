//! F# lexical roles. Grouped declaration headers and literal bodies have
//! their own boundaries so each editor can keep its native nesting.

mod scan;
mod vscode;
mod zed;

use scan::scan;
use vscode::{root, vscode};
use zed::zed;

crate::languages! {
    /// F# source, signatures and scripts (`.fs`, `.fsi`, `.fsx` and `.fsscript`).
    ///
    /// Declaration and pattern roles use local context. The scanner does not
    /// resolve names, evaluate conditional directives or infer offside blocks.
    struct FSharp => "fsharp";
}

#[derive(Clone, Copy)]
struct Part {
    role: Role,
    // Ionide keeps interpolation holes in the surrounding string, while
    // Zed highlights their nested F# expressions.
    in_hole: bool,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Quote {
    Double,
    Verbatim,
    Triple,
}

#[derive(Clone, Copy)]
enum Role {
    Binding,
    TypeDecl,
    Lambda,
    CaseFields,
    BindingName,
    Parameters,
    TypeSpan,
    Section,
    Import,
    ImportSegment,
    ImportSeparator,
    AttributeGroup,
    Namespace,
    Attribute,
    Type,
    Function,
    Builtin,
    Parameter,
    Constructor,
    Property,
    Receiver,
    Wildcard,
    Variable,
    Computation,
    Keyword,
    Modifier,
    Control,
    ControlWord,
    KeywordGroup,
    KeywordWord,
    Directive,
    Conditional,
    Operator,
    Compound,
    Arrow,
    Assign,
    CaseBar,
    Dot,
    Delimiter,
    Bracket,
    Fence,
    Special,
    Symbol,
    Boolean,
    Unit,
    Null,
    Number,
    Integer,
    Float,
    Character,
    String,
    Body(Quote),
    QuoteOpen,
    QuoteClose,
    Escape,
    Continuation,
    InvalidEscape,
    Printf,
    Format,
    LineComment(bool),
    DocParagraph,
    BlockComment(bool),
    NestedComment,
    CommentMark,
}

// nathanjcollins/zed-fsharp 0.0.12, languages/fsharp/highlights.scm.
crate::captures! {
    Keyword => "keyword",
    Preproc => "preproc",
    Operator => "operator",
    Punctuation => "punctuation",
    Delimiter => "punctuation.delimiter",
    Bracket => "punctuation.bracket",
    Special => "punctuation.special",
    Namespace => "namespace",
    Attribute => "attribute",
    Type => "type",
    Function => "function",
    Builtin => "function.builtin",
    Parameter => "variable.parameter",
    Variable => "variable",
    Receiver => "variable.special",
    Wildcard => "wildcard",
    Constructor => "constructor",
    Property => "property",
    Number => "number",
    String => "string",
    Format => "string.special",
    Boolean => "boolean",
    Constant => "constant",
    Literal => "constant.builtin",
    Comment => "comment",
    Doc => "comment.doc",
}
