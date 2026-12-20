//! PowerShell syntax. The scanner retains the variable, member and interpolation
//! boundaries needed by both editors, including inside nested script blocks.

mod scan;
mod words;

use crate::projection::{Scopes, Sink};
use scan::scan;

crate::languages! {
    /// PowerShell scripts, modules and data files. Command positions are determined
    /// syntactically, without looking up aliases, functions or loaded modules.
    struct PowerShell => "powershell";
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Block,
    Hashtable,
    Array,
    Parens,
    Parameters,
    Subexpression,
    Interpolation,
    Index,
    AttributeArgs,
}

#[derive(Clone, Copy)]
enum Variable {
    Named,
    Automatic,
    Constant,
    Language,
    Preference,
}

#[derive(Clone, Copy)]
enum Operator {
    Assignment,
    Arithmetic,
    Increment,
    Comparison,
    Unary,
    Negation,
    Logic,
    Bits,
    Format,
    Redirect,
    Range,
    Invoke,
    Pipe,
}

#[derive(Clone, Copy)]
enum Part {
    Keyword,
    Using,
    DirectiveKind,
    Requires,
    RequiresKeyword,
    Modifier,
    Declaration,
    FunctionHeader,
    FunctionPath,
    FunctionName,
    ClassName,
    Command,
    Cmdlet,
    WhereAlias,
    ForEachAlias,
    Parameter,
    Attribute,
    AttributeName,
    AttributeArg,
    TypeSpec,
    TypeName,
    VariablePath(Variable),
    Variable,
    Sigil,
    Scope,
    Drive,
    Members,
    Member,
    Method,
    HashAssignment,
    HashKey,
    Group(Group),
    OpenParen,
    CloseParen,
    OpenBrace,
    CloseBrace,
    OpenBracket,
    CloseBracket,
    ArraySigil,
    HashSigil,
    SubexpressionSigil,
    InterpolationSigil,
    InterpolationBegin,
    InterpolationBody,
    InterpolationEnd,
    AssignedValue,
    Operator(Operator),
    Terminator,
    Comma,
    Semicolon,
    Number,
    Hex,
    Decimal,
    Unit,
    Single,
    Double,
    HereSingle,
    HereDouble,
    QuoteBegin,
    QuoteEnd,
    Escape,
    StopParsing,
    LiteralArgs,
    LineComment,
    BlockComment,
    LineMarker,
    CommentBegin,
    CommentEnd,
}

// zed-extensions/powershell 0.4.3, languages/powershell/highlights.scm.
crate::captures! {
    Keyword => "keyword",
    Operator => "operator",
    Delimiter => "punctuation.delimiter",
    String => "string",
    Number => "number",
    Function => "function",
    Property => "property",
    Type => "type",
    Variable => "variable",
    Comment => "comment",
    Array => "array",
    AssignedValue => "assignvalue",
}

fn zed(_: PowerShell, part: Part) -> Option<Kind> {
    Some(match part {
        Part::Keyword | Part::Using | Part::Modifier | Part::Declaration => Kind::Keyword,
        Part::Operator(
            Operator::Assignment
            | Operator::Increment
            | Operator::Negation
            | Operator::Redirect
            | Operator::Pipe,
        ) => return None,
        Part::Operator(_) | Part::ForEachAlias => Kind::Operator,
        Part::Comma | Part::Semicolon => Kind::Delimiter,
        Part::Single | Part::Double | Part::HereSingle | Part::HereDouble => Kind::String,
        Part::Number => Kind::Number,
        Part::Command | Part::FunctionPath | Part::Method | Part::WhereAlias => Kind::Function,
        Part::Member => Kind::Property,
        Part::TypeSpec | Part::AttributeName => Kind::Type,
        Part::Variable => Kind::Variable,
        Part::LineComment | Part::BlockComment => Kind::Comment,
        Part::Group(Group::Array) => Kind::Array,
        Part::AssignedValue => Kind::AssignedValue,
        _ => return None,
    })
}

fn root(_: PowerShell) -> Scopes {
    &["source.powershell"]
}

// PowerShell/EditorSyntax 23eed76, as shipped in VS Code's powershell extension.
fn vscode(_: PowerShell, part: Part) -> Scopes {
    match part {
        Part::Keyword | Part::StopParsing | Part::WhereAlias | Part::ForEachAlias => {
            &["keyword.control.powershell"]
        }
        Part::Modifier => &["storage.modifier.powershell"],
        Part::Declaration | Part::TypeName => &["storage.type.powershell"],
        Part::FunctionHeader => &["meta.function.powershell"],
        Part::FunctionName => &["entity.name.function.powershell"],
        Part::ClassName => &["entity.name.function"],
        Part::Command => &[],
        Part::Cmdlet => &["support.function.powershell"],
        Part::Using => &["keyword.control.using.powershell"],
        Part::Requires => &["meta.requires.powershell"],
        Part::RequiresKeyword => &["keyword.control.requires.powershell"],
        Part::Parameter => &["variable.parameter.powershell"],
        Part::Attribute => &["meta.attribute.powershell"],
        Part::AttributeName => &["support.function.attribute.powershell"],
        Part::AttributeArg => &["variable.parameter.attribute.powershell"],
        Part::VariablePath(Variable::Named) | Part::HashKey => {
            &["variable.other.readwrite.powershell"]
        }
        Part::VariablePath(Variable::Language) => &["constant.language.powershell"],
        Part::VariablePath(Variable::Constant) => &["variable.other.constant.powershell"],
        Part::VariablePath(Variable::Automatic) => &["support.variable.automatic.powershell"],
        Part::VariablePath(Variable::Preference) => &["variable.language.powershell"],
        Part::Sigil => &["punctuation.definition.variable.powershell"],
        Part::Scope => &["storage.modifier.scope.powershell"],
        Part::Drive => &["support.variable.drive.powershell"],
        Part::Members => &["variable.other.member.powershell"],
        Part::HashAssignment => &["meta.hashtable.assignment.powershell"],
        Part::Group(Group::Block) => &["meta.scriptblock.powershell"],
        Part::Group(Group::Hashtable) => &["meta.hashtable.powershell"],
        Part::Group(Group::Array) => &["meta.group.array-expression.powershell"],
        Part::Group(Group::Parens | Group::Parameters) => {
            &["meta.group.simple.subexpression.powershell"]
        }
        Part::Group(Group::Subexpression) => &["meta.group.complex.subexpression.powershell"],
        Part::Group(Group::Interpolation) => &["meta.embedded.substatement.powershell"],
        Part::Group(Group::Index | Group::AttributeArgs) => &[],
        Part::OpenParen => &["punctuation.section.group.begin.powershell"],
        Part::CloseParen => &["punctuation.section.group.end.powershell"],
        Part::OpenBrace => &["punctuation.section.braces.begin.powershell"],
        Part::CloseBrace => &["punctuation.section.braces.end.powershell"],
        Part::OpenBracket => &["punctuation.section.bracket.begin.powershell"],
        Part::CloseBracket => &["punctuation.section.bracket.end.powershell"],
        Part::ArraySigil => &["keyword.other.array.begin.powershell"],
        Part::HashSigil => &["keyword.other.hashtable.begin.powershell"],
        Part::SubexpressionSigil => &[
            "keyword.other.substatement.powershell",
            "punctuation.definition.subexpression.powershell",
        ],
        Part::InterpolationSigil => &[
            "keyword.other.substatement.powershell",
            "punctuation.definition.substatement.powershell",
            "punctuation.section.embedded.substatement.begin.powershell",
        ],
        Part::InterpolationBegin => &[
            "punctuation.section.group.begin.powershell",
            "punctuation.section.embedded.substatement.begin.powershell",
        ],
        Part::InterpolationBody => &["interpolated.complex.source.powershell"],
        Part::InterpolationEnd => &[
            "punctuation.section.group.end.powershell",
            "punctuation.section.embedded.substatement.end.powershell",
        ],
        Part::Operator(Operator::Assignment | Operator::Arithmetic | Operator::Increment) => {
            &["keyword.operator.assignment.powershell"]
        }
        Part::Operator(Operator::Comparison) => &["keyword.operator.comparison.powershell"],
        Part::Operator(Operator::Logic) => &["keyword.operator.logical.powershell"],
        Part::Operator(Operator::Bits) => &["keyword.operator.bitwise.powershell"],
        Part::Operator(Operator::Format) => &["keyword.operator.string-format.powershell"],
        Part::Operator(Operator::Unary | Operator::Negation) => {
            &["keyword.operator.unary.powershell"]
        }
        Part::Operator(Operator::Redirect) => &["keyword.operator.redirection.powershell"],
        Part::Operator(Operator::Range) => &["keyword.operator.range.powershell"],
        Part::Operator(Operator::Invoke | Operator::Pipe) | Part::Comma => {
            &["keyword.operator.other.powershell"]
        }
        Part::Terminator | Part::Semicolon => &["punctuation.terminator.statement.powershell"],
        Part::Hex => &["constant.numeric.hex.powershell"],
        Part::Decimal => &["constant.numeric.integer.powershell"],
        Part::Unit | Part::DirectiveKind => &["keyword.other.powershell"],
        Part::Single => &["string.quoted.single.powershell"],
        Part::Double => &["string.quoted.double.powershell"],
        Part::HereSingle => &["string.quoted.single.heredoc.powershell"],
        Part::HereDouble => &["string.quoted.double.heredoc.powershell"],
        Part::QuoteBegin => &["punctuation.definition.string.begin.powershell"],
        Part::QuoteEnd => &["punctuation.definition.string.end.powershell"],
        Part::Escape => &["constant.character.escape.powershell"],
        Part::LiteralArgs => &["string.unquoted.powershell"],
        Part::LineComment => &["comment.line.powershell"],
        Part::BlockComment => &["comment.block.powershell"],
        Part::LineMarker => &["punctuation.definition.comment.powershell"],
        Part::CommentBegin => &["punctuation.definition.comment.block.begin.powershell"],
        Part::CommentEnd => &["punctuation.definition.comment.block.end.powershell"],
        Part::Variable
        | Part::TypeSpec
        | Part::Member
        | Part::Method
        | Part::AssignedValue
        | Part::Number
        | Part::FunctionPath => &[],
    }
}
