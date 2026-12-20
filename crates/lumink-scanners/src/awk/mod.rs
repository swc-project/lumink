//! AWK and GNU awk. Patterns and fields have their own parent captures in
//! Zed. The TextMate grammar instead distinguishes command and builtin sets.

mod scan;

use crate::projection::Scopes;
use scan::scan;

crate::languages! {
    /// AWK scripts and common gawk extensions, including typed regexp constants,
    /// namespace-qualified names and the per-file patterns.
    struct Awk => "awk";
}

crate::captures! {
    Namespace => "namespace",
    Variable => "variable",
    Keyword => "keyword",
    Operator => "operator",
    Function => "function",
    Number => "number",
    String => "string",
    Regexp => "regexp",
    Comment => "comment",
}

#[derive(Clone, Copy)]
enum Name {
    User,
    Standard,
    Nawk,
    Gawk,
    Function,
    NawkFunction,
    GawkFunction,
    NawkCommand,
    BellCommand,
}

impl Name {
    fn classify(word: &str) -> Self {
        match word {
            "FILENAME" | "FS" | "NF" | "NR" | "OFMT" | "OFS" | "ORS" | "RS" => Self::Standard,
            "ARGC" | "ARGV" | "CONVFMT" | "ENVIRON" | "FNR" | "RLENGTH" | "RSTART" | "SUBSEP" => {
                Self::Nawk
            }
            "ARGIND" | "BINMODE" | "ERRNO" | "FIELDWIDTHS" | "FPAT" | "FUNCTAB" | "IGNORECASE"
            | "LINT" | "PREC" | "PROCINFO" | "ROUNDMODE" | "RT" | "SYMTAB" | "TEXTDOMAIN" => {
                Self::Gawk
            }
            "exp" | "int" | "log" | "sqrt" | "index" | "length" | "split" | "sprintf"
            | "substr" => Self::Function,
            "atan2" | "cos" | "rand" | "sin" | "srand" | "gsub" | "match" | "sub" | "tolower"
            | "toupper" => Self::NawkFunction,
            "and" | "asort" | "asorti" | "bindtextdomain" | "compl" | "dcgettext"
            | "dcngettext" | "gensub" | "isarray" | "lshift" | "mktime" | "or" | "patsplit"
            | "rshift" | "strftime" | "strtonum" | "systime" | "typeof" | "xor" => {
                Self::GawkFunction
            }
            "close" | "system" => Self::NawkCommand,
            "fflush" => Self::BellCommand,
            _ => Self::User,
        }
    }
}

#[derive(Clone, Copy)]
enum Part {
    Pattern,
    SpecialPattern,
    Directive,
    Namespace,
    NamespaceSeparator,
    FunctionKeyword,
    Definition,
    Function,
    Parameter,
    ParametersBegin,
    ParametersEnd,
    Name(Name),
    Field,
    FieldNumber,
    Control,
    Command,
    NextFile,
    Delete,
    Getline,
    GetlineWord,
    Input,
    In,
    Membership,
    Comparison,
    Arithmetic,
    Assignment,
    Boolean,
    Ternary,
    Pipe,
    Paren,
    Index,
    Comma,
    FieldIndex,
    Number,
    String,
    QuoteBegin,
    QuoteEnd,
    Escape,
    Regexp,
    SlashBegin,
    SlashEnd,
    RegexpBody,
    Comment,
}

// dangh/zed-awk 0.0.1, languages/awk/highlights.scm. The query matches both
// an identifier and its role as a function name or a field's operand.
fn zed(_: Awk, part: Part) -> Option<Kind> {
    Some(match part {
        Part::Pattern | Part::SpecialPattern | Part::Directive | Part::Namespace => Kind::Namespace,
        Part::Name(_) | Part::Definition | Part::Parameter | Part::Field | Part::FieldNumber => {
            Kind::Variable
        }
        Part::FunctionKeyword
        | Part::Control
        | Part::Command
        | Part::NextFile
        | Part::Delete
        | Part::Getline
        | Part::In => Kind::Keyword,
        Part::Comparison
        | Part::Arithmetic
        | Part::Assignment
        | Part::Boolean
        | Part::Ternary
        | Part::Pipe
        | Part::Membership
        | Part::NamespaceSeparator => Kind::Operator,
        Part::Function => Kind::Function,
        Part::Number | Part::FieldIndex => Kind::Number,
        Part::String => Kind::String,
        Part::Regexp => Kind::Regexp,
        Part::Comment => Kind::Comment,
        Part::ParametersBegin
        | Part::ParametersEnd
        | Part::Paren
        | Part::Index
        | Part::Comma
        | Part::Input
        | Part::GetlineWord
        | Part::QuoteBegin
        | Part::QuoteEnd
        | Part::Escape
        | Part::SlashBegin
        | Part::SlashEnd
        | Part::RegexpBody => return None,
    })
}

fn root(_: Awk) -> Scopes {
    &["source.awk"]
}

// luggage66/vscode-awk 0.0.2, syntaxes/awk.tmLanguage. Keep the declared
// regexp scopes even without the grammar's optional source.regexp dependency.
fn vscode(_: Awk, part: Part) -> Scopes {
    match part {
        Part::SpecialPattern => &["constant.language.awk"],
        Part::FunctionKeyword => &["storage.type.function.awk"],
        Part::Definition => &["entity.name.function.awk"],
        Part::Parameter => &["variable.parameter.function.awk"],
        Part::ParametersBegin => &["punctuation.definition.parameters.begin.awk"],
        Part::ParametersEnd => &["punctuation.definition.parameters.end.awk"],
        Part::Name(Name::Standard) | Part::FieldNumber => &["variable.language.awk"],
        Part::Name(Name::Nawk) => &["variable.language.nawk"],
        Part::Name(Name::Gawk) => &["variable.language.gawk"],
        Part::Name(Name::Function) => &["support.function.awk"],
        Part::Name(Name::NawkFunction) => &["support.function.nawk"],
        Part::Name(Name::GawkFunction) => &["support.function.gawk"],
        Part::Control | Part::Directive => &["keyword.control.awk"],
        Part::Command => &["keyword.other.command.awk"],
        Part::Name(Name::NawkCommand) | Part::Delete | Part::GetlineWord => {
            &["keyword.other.command.nawk"]
        }
        Part::Name(Name::BellCommand) | Part::NextFile => &["keyword.other.command.bell-awk"],
        Part::Comparison | Part::Input | Part::In => &["keyword.operator.comparison.awk"],
        Part::Arithmetic => &["keyword.operator.arithmetic.awk"],
        Part::Assignment => &["keyword.operator.assignment.awk"],
        Part::Boolean => &["keyword.operator.boolean.awk"],
        Part::Ternary => &["keyword.operator.trinary.awk"],
        Part::Paren => &["meta.brace.round.awk"],
        Part::Index => &["keyword.operator.index.awk"],
        Part::Comma => &["punctuation.separator.parameters.awk"],
        Part::Number => &["constant.numeric.awk"],
        Part::String => &["string.quoted.double.awk"],
        Part::QuoteBegin => &["punctuation.definition.string.begin.awk"],
        Part::QuoteEnd => &["punctuation.definition.string.end.awk"],
        Part::Escape => &["constant.character.escape.awk"],
        Part::SlashBegin => &["punctuation.definition.regex.begin.awk"],
        Part::SlashEnd => &["punctuation.definition.regex.end.awk"],
        Part::RegexpBody => &["string.regexp"],
        Part::Comment => &["comment.line.number-sign.awk"],
        Part::Pattern
        | Part::Namespace
        | Part::NamespaceSeparator
        | Part::Function
        | Part::Name(Name::User)
        | Part::Field
        | Part::Getline
        | Part::Pipe
        | Part::Membership
        | Part::FieldIndex
        | Part::Regexp => &[],
    }
}
