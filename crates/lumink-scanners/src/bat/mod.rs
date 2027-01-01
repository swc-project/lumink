//! Windows command scripts. Zed captures follow pleahmacaka/zed-batch
//! 0.4.0 (languages/batch/highlights.scm). Scope paths use VS Code's
//! bat/syntaxes/batchfile.tmLanguage.json (mmims/language-batchfile 6154ae2).

mod expansion;
mod scan;

use crate::projection::{Scopes, Sink};

crate::languages! {
    /// Windows Batch and CMD scripts, including parameters and delayed expansion.
    /// Recognizes substitutions syntactically without evaluating environment state.
    struct Batch => "bat";
}

crate::captures! {
    Comment => "comment",
    Label => "label",
    Keyword => "keyword",
    Function => "function",
    Constant => "constant",
    Operator => "operator",
    Variable => "variable",
    Special => "variable.special",
    String => "string",
    Target => "string.special",
    Number => "number",
    Bracket => "punctuation.bracket",
}

#[derive(Clone, Copy)]
enum Part {
    Comment,
    Rem,
    RemMarker,
    ColonComment,
    ColonMarker,
    Label,
    Command,
    Function,
    At,
    CommandWord,
    Special,
    Statement,
    Flow,
    Condition,
    Comparison,
    Logical,
    Repeat,
    For,
    In,
    Do,
    Group,
    Bracket,
    Open,
    Close,
    Separator,
    Conditional,
    Pipe,
    Redirect,
    RedirectSign,
    Target,
    NullDevice,
    Option,
    OptionEqual,
    Literal,
    Quoted,
    QuoteStart,
    QuoteEnd,
    Escape,
    Number,
    Set,
    Prompt,
    Math,
    Arithmetic,
    Assign,
    Augmented,
    Name,
    Reference,
    Variable,
    System,
    Parameter,
    LoopParameter,
    Sigil,
    VariableStart,
    VariableEnd,
    Substring,
    Substitution,
    Replacement,
    Numeric,
}

fn root(_: Batch) -> Scopes {
    &["source.batchfile"]
}

fn zed(_: Batch, part: Part) -> Option<Kind> {
    use Part::*;
    Some(match part {
        Comment | ColonComment => Kind::Comment,
        Label => Kind::Label,
        Command | Function => Kind::Function,
        Statement | Repeat | Set => Kind::Keyword,
        Conditional | Comparison | Pipe | Redirect | OptionEqual => Kind::Operator,
        Option => Kind::Constant,
        Name | Reference => Kind::Variable,
        System => Kind::Special,
        Literal => Kind::String,
        Target => Kind::Target,
        Bracket => Kind::Bracket,
        Number => Kind::Number,
        _ => return None,
    })
}

fn vscode(_: Batch, part: Part) -> Scopes {
    use Part::*;
    match part {
        Rem => &["comment.line.rem.batchfile"],
        RemMarker => &["keyword.command.rem.batchfile"],
        ColonComment => &["comment.line.colon.batchfile"],
        ColonMarker => &["punctuation.definition.comment.batchfile"],
        Command | CommandWord | Set => &["keyword.command.batchfile"],
        At => &["keyword.operator.at.batchfile"],
        Special => &["keyword.other.special-method.batchfile"],
        Flow => &["keyword.control.statement.batchfile"],
        Condition => &["keyword.control.conditional.batchfile"],
        Comparison => &["keyword.operator.comparison.batchfile"],
        Logical => &["keyword.operator.logical.batchfile"],
        Repeat => &["meta.block.repeat.batchfile"],
        For => &["keyword.control.repeat.batchfile"],
        In => &["keyword.control.repeat.in.batchfile"],
        Do => &["keyword.control.repeat.do.batchfile"],
        Group => &["meta.group.batchfile"],
        Open => &["punctuation.section.group.begin.batchfile"],
        Close => &["punctuation.section.group.end.batchfile"],
        Separator => &["punctuation.separator.batchfile"],
        Conditional => &["keyword.operator.conditional.batchfile"],
        Pipe => &["keyword.operator.pipe.batchfile"],
        RedirectSign => &["keyword.operator.redirection.batchfile"],
        NullDevice => &["constant.language.batchfile"],
        Quoted => &["string.quoted.double.batchfile"],
        QuoteStart => &["punctuation.definition.string.begin.batchfile"],
        QuoteEnd => &["punctuation.definition.string.end.batchfile"],
        Escape => &["constant.character.escape.batchfile"],
        Number | Numeric => &["constant.numeric.batchfile"],
        Prompt => &["meta.prompt.set.batchfile"],
        Math => &["meta.expression.set.batchfile"],
        Arithmetic => &["keyword.operator.arithmetic.batchfile"],
        Assign => &["keyword.operator.assignment.batchfile"],
        Augmented => &["keyword.operator.assignment.augmented.batchfile"],
        Name | Variable => &["variable.other.readwrite.batchfile"],
        Parameter => &["variable.parameter.batchfile"],
        LoopParameter => &["variable.parameter.repeat.batchfile"],
        Sigil => &["punctuation.definition.variable.batchfile"],
        VariableStart => &["punctuation.definition.variable.begin.batchfile"],
        VariableEnd => &["punctuation.definition.variable.end.batchfile"],
        Substring => &["meta.variable.substring.batchfile"],
        Substitution => &["meta.variable.substitution.batchfile"],
        Replacement => &["string.unquoted.batchfile"],
        Comment | Label | Function | Statement | Redirect | Target | Option | OptionEqual
        | Literal | Reference | System | Bracket => &[],
    }
}

fn scan(_: Batch, source: &str, sink: &mut impl Sink<Part>) {
    scan::document(source, sink);
}
