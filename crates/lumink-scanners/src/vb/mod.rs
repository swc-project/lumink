//! Visual Basic shares a case-insensitive scanner across script and module
//! bodies. Names keep their original bytes, including escaped identifiers.

mod scan;
mod words;

use crate::projection::{Scopes, Sink};
use scan::scan;

crate::languages! {
    /// Visual Basic .NET source files.
    struct VisualBasic => "vb";
}

#[derive(Clone, Copy)]
struct Part {
    role: Role,
    region: Region,
}

// TextMate groups an entire unmodified routine header. Zed instead groups
// preprocessor lines. Keep the inner roles available to the other editor.
#[derive(Clone, Copy, PartialEq)]
enum Region {
    Body,
    Header,
    Directive,
}

#[derive(Clone, Copy)]
enum Role {
    Keyword,
    Control,
    Storage,
    Modifier,
    WordOperator,
    Operator,
    Primitive,
    DeclaredType,
    TypeReference,
    Constant,
    Boolean,
    Nothing,
    Receiver,
    Constructor,
    Routine,
    RoutineKey,
    Call,
    Intrinsic,
    Property,
    Parameter,
    Variable,
    Attribute,
    Label,
    Number,
    Date,
    Literal,
    Quoted,
    QuoteBegin,
    QuoteEnd,
    Escape,
    InterpolationPrefix,
    Format,
    Comment,
    CommentMarker,
    Directive,
    Bracket,
    Delimiter,
    Round,
    RoundBegin,
    RoundEnd,
    Header,
    Parameters,
    ParametersBegin,
    ParametersEnd,
    Dim,
    DimName,
    DimComma,
    StorageClause,
    ControlClause,
    Indentation,
    Spaces(bool),
    Tab(bool),
}

crate::captures! {
    Keyword => "keyword",
    Type => "type",
    Builtin => "type.builtin",
    Constant => "constant",
    Boolean => "boolean",
    Nothing => "constant.builtin",
    Receiver => "variable.special",
    Function => "function",
    Constructor => "constructor",
    Property => "property",
    Parameter => "variable.parameter",
    Attribute => "attribute",
    Label => "label",
    Number => "number",
    String => "string",
    Special => "string.special",
    Comment => "comment",
    Directive => "preproc",
    Operator => "operator",
    Bracket => "punctuation.bracket",
    Delimiter => "punctuation.delimiter",
}

// rzwibowo/zed-vb 0.1.0, languages/vbnet/highlights.scm. Preserve the
// overlapping function and property captures on an invoked member.
fn zed(_: VisualBasic, part: Part) -> Option<Kind> {
    use Role::*;
    if part.region == Region::Directive {
        return None;
    }
    Some(match part.role {
        Keyword | Control | Storage | RoutineKey | Modifier | WordOperator => Kind::Keyword,
        Operator => Kind::Operator,
        Primitive => Kind::Builtin,
        DeclaredType => Kind::Type,
        Constant => Kind::Constant,
        Boolean => Kind::Boolean,
        Nothing => Kind::Nothing,
        Receiver => Kind::Receiver,
        Routine | Call | Intrinsic => Kind::Function,
        Constructor => Kind::Constructor,
        Property => Kind::Property,
        Parameter => Kind::Parameter,
        Attribute => Kind::Attribute,
        Label => Kind::Label,
        Number => Kind::Number,
        Literal => Kind::String,
        Date | Format => Kind::Special,
        Comment => Kind::Comment,
        Directive => Kind::Directive,
        Bracket | RoundBegin | RoundEnd | ParametersBegin | ParametersEnd => Kind::Bracket,
        Delimiter | DimComma => Kind::Delimiter,
        _ => return None,
    })
}

fn root(_: VisualBasic) -> Scopes {
    &["source.asp.vb.net"]
}

// VS Code extensions/vb/syntaxes/asp-vb-net.tmLanguage.json (72d44550).
// The bundled grammar predates interpolation, REM and VB's radix prefixes.
// Reuse its vocabulary while retaining the actual VB literal boundaries.
fn vscode(_: VisualBasic, part: Part) -> Scopes {
    use Role::*;
    if part.region == Region::Header {
        return match part.role {
            Header => &["meta.function.asp"],
            RoutineKey => &["storage.type.function.asp"],
            Routine | Constructor => &["entity.name.function.asp"],
            ParametersBegin | ParametersEnd => &["punctuation.definition.parameters.asp"],
            Parameters => &["variable.parameter.function.asp"],
            _ => &[],
        };
    }
    match part.role {
        Storage | StorageClause | RoutineKey => &["storage.type.asp"],
        Control | ControlClause => &["keyword.control.asp"],
        Modifier => &["storage.modifier.asp"],
        WordOperator => &["keyword.operator.asp"],
        Operator | InterpolationPrefix => &["keyword.operator.js"],
        Primitive | DeclaredType | TypeReference | Attribute => &["support.type.vb.asp"],
        Boolean | Nothing | Date | Constant | Receiver => &["constant.language.asp"],
        Routine | Call | Constructor => &["support.function.asp", "entity.name.function.asp"],
        Intrinsic => &["support.function.vb.asp"],
        Variable | Parameter => &["variable.other.asp"],
        Number => &["constant.numeric.asp"],
        Dim => &["variable.other.dim.asp"],
        DimName => &["variable.other.bfeac.asp"],
        DimComma => &["meta.separator.comma.asp"],
        Quoted => &["string.quoted.double.asp"],
        QuoteBegin => &["punctuation.definition.string.begin.asp"],
        QuoteEnd => &["punctuation.definition.string.end.asp"],
        Escape => &["constant.character.escape.apostrophe.asp"],
        Comment => &["comment.line.apostrophe.asp"],
        CommentMarker => &["punctuation.definition.comment.asp"],
        Round => &["meta.round-brackets"],
        RoundBegin | ParametersBegin => &["punctuation.section.round-brackets.begin.asp"],
        RoundEnd | ParametersEnd => &["punctuation.section.round-brackets.end.asp"],
        Indentation => &["meta.leading-space"],
        Spaces(true) => &["meta.odd-tab.spaces"],
        Spaces(false) => &["meta.even-tab.spaces"],
        Tab(true) => &["meta.odd-tab.tabs"],
        Tab(false) => &["meta.even-tab.tabs"],
        Keyword | Property | Label | Literal | Format | Directive | Bracket | Delimiter
        | Header | Parameters => &[],
    }
}
