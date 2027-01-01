//! Command positions, regular expressions, and replacement strings have
//! different delimiter and escape rules in sed.

mod scan;
mod scopes;

use crate::projection::Scopes;
use scan::scan;
use scopes::{vscode, zed};

crate::languages! {
    /// A sed script with POSIX commands and GNU extensions.
    ///
    /// Patterns use basic regular expressions unless a sed shebang specifies
    /// an extended mode. Source text in an execute command is never evaluated.
    struct Sed => "sed";
}

fn root(_: Sed) -> Scopes {
    &["source.sed"]
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Operand {
    Text,
    Replacement,
    Translation,
}

#[derive(Clone, Copy)]
enum Part {
    CommentLine,
    CommentMarker,
    Comment,
    Directive,
    Separator,
    Block,
    AddressNumber,
    LastLine,
    Range,
    Step,
    Negation,
    Command,
    LabelMarker,
    Branch,
    Label,
    Version,
    Filename,
    WriteFilename,
    Delimiter,
    AddressStart,
    DelimiterByte,
    Flags,
    Flag,
    Occurrence,

    Body(Operand),
    TextStart,
    Text,
    Escape,
    Continuation,
    CaseConversion,
    WholeMatch,
    Reference,

    AddressPattern,
    SearchPattern,
    Character,
    RegexEscape,
    Backreference,
    Anchor,
    Group,
    Alternation,
    RegexOperator,
    Wildcard,
    Shorthand,
    Quantifier,
    Interval,
    Count,
    Set,
    Bracket,
    Comma,
    SetOperator,
    ClassMarker,
    ClassName,
}

// konomanoasa/tree-sitter-sed 0.28.0, queries/highlights.scm.
crate::captures! {
    Comment => "comment",
    Directive => "keyword.directive",
    Command => "keyword",
    Modifier => "keyword.modifier",
    Label => "label",
    Filename => "string.special.path",
    String => "string",
    Number => "number",
    Constant => "constant.builtin",
    Operator => "operator",
    Bracket => "punctuation.bracket",
    Delimiter => "punctuation.delimiter",
    Special => "punctuation.special",
    Character => "character.special",
    Regex => "string.regexp",
    Reference => "string.special.symbol",
    Escape => "string.escape",
}
