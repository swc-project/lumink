//! Query pipelines use the same expression scanner in table operators,
//! function bodies and dynamic values. Typed literals have different
//! boundaries in Zed and TextMate, so keep both the value and its parts.

mod scan;
mod words;

use crate::projection::Scopes;
use scan::scan;

crate::languages! {
    /// Kusto Query Language (KQL), including query statements and management
    /// commands. Table and column roles are inferred from the surrounding syntax
    /// without connecting to a cluster or looking up user-defined functions.
    struct Kusto => "kusto";
}

// zholobov/zed-kusto 0.1.0, languages/kusto/highlights.scm.
crate::captures! {
    Comment => "comment",
    String => "string",
    Date => "string.special",
    Number => "number",
    Boolean => "boolean",
    Null => "constant.builtin",
    Constant => "constant",
    Type => "type",
    Directive => "keyword.directive",
    Keyword => "keyword",
    Variable => "variable",
    Function => "function",
    Call => "function.call",
    Parameter => "variable.parameter",
    Table => "namespace",
    Property => "property",
    Operator => "operator",
    Bracket => "punctuation.bracket",
    Delimiter => "punctuation.delimiter",
}

#[derive(Clone, Copy)]
enum Literal {
    Number,
    Span,
    Date,
    Guid,
    Bool,
    Type,
}

#[derive(Clone, Copy)]
enum Part {
    Statement,
    Tabular,
    Clause,
    Option,
    Direction,
    Flavor,
    Chart,
    Side,
    Directive,
    Command,
    FunctionKeyword,
    Table,
    Name,
    Parameter,
    Property,
    Lambda,
    Call,
    Builtin,
    Deprecated,
    DataTable,
    ClientParameter,
    Symbol,
    WordOperator,
    OperatorText,
    Bracket,
    Delimiter,
    Type,
    Comment,
    String(u8),
    Number,
    Boolean,
    Null,
    Guid,
    // A single Zed capture with separate TextMate scopes for its components.
    Literal(Literal),
    TypeName,
    Magnitude,
    Unit,
    Value,
}

fn zed(_: Kusto, part: Part) -> Option<Kind> {
    Some(match part {
        Part::Statement
        | Part::Tabular
        | Part::Clause
        | Part::Option
        | Part::Direction
        | Part::DataTable => Kind::Keyword,
        Part::Directive => Kind::Directive,
        Part::FunctionKeyword | Part::Name | Part::Side => Kind::Variable,
        Part::Table => Kind::Table,
        Part::Parameter | Part::ClientParameter => Kind::Parameter,
        Part::Property | Part::Chart => Kind::Property,
        Part::Lambda => Kind::Function,
        Part::Call | Part::Builtin | Part::Deprecated => Kind::Call,
        Part::Symbol | Part::WordOperator => Kind::Operator,
        Part::Bracket => Kind::Bracket,
        Part::Delimiter => Kind::Delimiter,
        Part::Type | Part::Literal(Literal::Type) => Kind::Type,
        Part::Comment => Kind::Comment,
        Part::String(_) => Kind::String,
        Part::Number | Part::Literal(Literal::Number | Literal::Span) => Kind::Number,
        Part::Boolean | Part::Literal(Literal::Bool) => Kind::Boolean,
        Part::Null => Kind::Null,
        Part::Flavor | Part::Guid | Part::Literal(Literal::Guid) => Kind::Constant,
        Part::Literal(Literal::Date) => Kind::Date,
        Part::Command
        | Part::OperatorText
        | Part::TypeName
        | Part::Magnitude
        | Part::Unit
        | Part::Value => return None,
    })
}

// Microsoft vscode-ext-kusto 0.6.0, syntaxes/kusto.tmLanguage.
// Its syntax grammar leaves unbound names and punctuation at the root.
fn root(_: Kusto) -> Scopes {
    &["source.kusto"]
}

fn vscode(_: Kusto, part: Part) -> Scopes {
    match part {
        Part::Statement | Part::Command => &["keyword.control.kusto"],
        Part::Tabular => &["keyword.operator.special.kusto"],
        Part::Option | Part::WordOperator | Part::OperatorText => &["keyword.operator.kusto"],
        Part::Direction | Part::Flavor | Part::Side => &["keyword.other.kusto"],
        Part::Clause => &["keyword.operator.word"],
        Part::Chart | Part::Builtin | Part::DataTable => &["support.function"],
        Part::Deprecated => &["invalid.deprecated"],
        Part::Lambda => &["entity.function.name.lambda.kusto"],
        Part::FunctionKeyword | Part::Unit => &["variable.language"],
        Part::ClientParameter => &["string.variable"],
        Part::Type | Part::TypeName => &["storage.type"],
        Part::Comment => &["comment.line"],
        Part::String(b'\'') => &["string.quoted.single"],
        Part::String(_) => &["string.quoted.double"],
        Part::Number | Part::Magnitude => &["constant.numeric"],
        Part::Boolean | Part::Null | Part::Value | Part::Guid => &["constant.language"],
        Part::Directive
        | Part::Table
        | Part::Name
        | Part::Parameter
        | Part::Property
        | Part::Call
        | Part::Symbol
        | Part::Bracket
        | Part::Delimiter
        | Part::Literal(_) => &[],
    }
}
