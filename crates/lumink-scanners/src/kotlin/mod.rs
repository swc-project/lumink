//! Kotlin source and scripts share a scanner. The role stream preserves
//! simultaneous captures, such as an identifier used as a member and a call.

mod literals;
mod names;
mod project;
mod scan;

use crate::projection::{Scopes, Sink};
use project::{vscode, zed};

crate::languages! {
    /// Lexical Kotlin, including Kotlin scripts and the Kotlin syntax in Gradle files.
    ///
    /// Identifies declarations, calls, type positions and string templates with
    /// local context. Names are not resolved against imports or a classpath.
    struct Kotlin => "kotlin";
}

// Vocabulary and overlapping captures from zed-extensions/kotlin 0.3.5,
// languages/kotlin/highlights.scm (fwcd/tree-sitter-kotlin).
crate::captures! {
    Variable => "variable",
    BuiltinVariable => "variable.builtin",
    Property => "property",
    Constant => "constant",
    Type => "type",
    BuiltinType => "type.builtin",
    Namespace => "namespace",
    Include => "include",
    Label => "label",
    Function => "function",
    BuiltinFunction => "function.builtin",
    Constructor => "constructor",
    Parameter => "parameter",
    Comment => "comment",
    Doc => "comment.doc",
    Float => "float",
    Number => "number",
    Boolean => "boolean",
    Character => "character",
    String => "string",
    Escape => "string.escape",
    Regex => "string.regex",
    Keyword => "keyword",
    Fun => "keyword.function",
    Return => "keyword.return",
    Attribute => "attribute",
    Operator => "operator",
    Bracket => "punctuation.bracket",
    Delimiter => "punctuation.delimiter",
    Special => "punctuation.special",
    None => "none",
}

fn root(_: Kotlin) -> Scopes {
    &["source.kotlin"]
}

fn scan(_: Kotlin, source: &str, sink: &mut impl Sink<Part>) {
    Scanner {
        source,
        bytes: source.as_bytes(),
        sink,
        pos: 0,
    }
    .code(0);
}

struct Scanner<'a, S> {
    source: &'a str,
    bytes: &'a [u8],
    sink: &'a mut S,
    pos: usize,
}

#[derive(Clone, Copy)]
enum Part {
    LineComment,
    BlockComment(bool),
    Doc,
    DocTag,
    DocParameter,
    Package,
    PackageKeyword,
    Import,
    ImportKeyword,
    Include,
    Path,
    Wildcard,
    Identifier,
    Implicit,
    SelfRef,
    Field,
    Label,
    Property,
    EnumEntry,
    Parameter,
    Type,
    BuiltinType,
    ClassName,
    ObjectName,
    Receiver,
    TypeName,
    Constructor,
    Initializer,
    Accessor,
    Function,
    Call,
    BuiltinCall,
    Reference,
    Annotation,
    Site,
    Attribute,
    Class,
    Object,
    Alias,
    Fun,
    Binding,
    Modifier,
    Control,
    Catch,
    Jump,
    JumpKeyword,
    Boolean,
    Null,
    Integer,
    Binary,
    Hex,
    Float,
    Unsuffixed,
    Character,
    String,
    Regex,
    CharacterEscape,
    Escape,
    Substitution,
    Dollar,
    Expression,
    Hole,
    Begin,
    End,
    Bracket,
    Delimiter,
    Symbol,
    WordOperator,
    Arrow,
    Compare,
    Assign,
    Compound,
    Arithmetic,
    Logic,
    Increment,
    Range,
}
