//! Make consumes its own references before handing command text to the
//! shell. Preserve both sets of boundaries, including inside shell quotes.

mod expand;
mod recipe;
mod scan;
mod vscode;
mod zed;

use crate::projection::{Scopes, Sink};
use crate::{
    ascii,
    shell::{self, ShellDialect},
};
use scan::scan;
use vscode::vscode;
use zed::zed;

crate::languages! {
    /// Makefiles, including GNU Make rules, directives, expansions and recipes.
    ///
    /// Shell commands default to sh. Literal assignments to SHELL and
    /// .RECIPEPREFIX apply to subsequent lines. Includes, conditionals and
    /// variable values are never evaluated.
    struct Makefile => "makefile";
}

shell::captures! {
    Conditional => "conditional",
    Import => "include",
    Definition => "keyword.function",
    Exception => "exception",
    Danger => "text.danger",
    Warning => "text.warning",
    Note => "text.note",
    Builtin => "constant.builtin",
    Macro => "constant.macro",
}

fn root(_: Makefile) -> Scopes {
    &["source.makefile"]
}

#[derive(Clone, Copy)]
enum Part<'s> {
    Comment,
    Hash,
    Indent,
    Continuation,
    Conditional,
    Condition,
    Directive(&'s str),
    ElseIf,
    ConditionWord,
    AssignmentName,
    Variable,
    BuiltinVariable,
    Name(&'s str),
    Text,
    Diagnostic(&'s str),
    Operator,
    Substitution,
    Rule,
    Target(&'s str),
    Pattern,
    Colon,
    Prerequisites,
    Separator,
    Placeholder,
    Bracket,
    Comma,
    Reference,
    Marker,
    Dollar,
    Short,
    Automatic,
    Call,
    Function(&'s str),
    Recipe,
    Flags(&'s str),
    Flag,
    Shell,
    Script(shell::Fragment),
}

const MAX_DEPTH: usize = 32;

struct Scanner<'s, 'out, S> {
    source: &'s str,
    sink: &'out mut S,
    shell: ShellDialect,
    prefix: char,
    one_shell: bool,
    shell_depth: u8,
    definitions: usize,
    conditions: usize,
}
