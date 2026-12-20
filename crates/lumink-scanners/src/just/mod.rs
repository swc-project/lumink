//! Just expressions and command bodies have independent quoting and comments.
//! A recipe selects a shell only after its attributes, signature and shebang.

mod scan;

use crate::projection::Scopes;
use crate::shell;
use scan::scan;

crate::languages! {
    /// Syntax highlighting for Just command files and modules.
    ///
    /// Commands reuse the selected sh, Bash or Zsh scanner. Other script
    /// interpreters keep an enclosing language scope. No command is evaluated.
    struct Just => "just";
}

// jackTabsCode/zed-just 0.2.0, languages/just/{highlights,injections}.scm.
// The recipe body can also emit all of the shell grammar's captures.
shell::captures! {
    Import => "keyword.control.import",
    Conditional => "keyword.control.conditional",
    Parameter => "variable.parameter",
    Namespace => "namespace",
    Boolean => "constant.builtin.boolean",
    Escape => "constant.character.escape",
    LineComment => "comment.line",
    Attribute => "attribute",
    Error => "error",
}

#[derive(Clone, Copy)]
enum Part {
    Comment,
    Shebang,
    Reserved,
    Import,
    Module,
    ModuleName,
    Optional,
    Alias,
    AliasTarget,
    Setting(bool),
    Assign,
    Binding,
    Attribute(bool),
    AttributeColon,
    RecipePrefix,
    RecipeName,
    PrivateRecipe,
    PrivateMarker,
    PrivateLabel,
    Dependency,
    RecipeColon,
    Parameter,
    Variadic,
    Default,
    LinePrefix,
    Quiet,
    Suppress,
    Boolean,
    Name,
    Call,
    BuiltinCall,
    Builtin,
    Conditional,
    Concat,
    Join,
    And,
    Or,
    Comparison,
    Operator,
    Comma,
    Bracket,
    InvalidNumber,
    Quoted(Quote),
    QuoteStart(Quote),
    Expansion,
    Escape,
    External,
    Backtick,
    Interpolation,
    InterpolationMark,
    Code(Interpreter),
    Script(shell::Fragment),
}

#[derive(Clone, Copy)]
struct Quote {
    raw: bool,
    triple: bool,
}

#[derive(Clone, Copy)]
enum Interpreter {
    Shell(shell::ShellDialect),
    Python,
    JavaScript,
    TypeScript,
    Perl,
    Ruby,
    Fish,
    PowerShell,
    Unknown,
}

fn root(_: Just) -> Scopes {
    &["source.just"]
}

fn zed(_: Just, part: Part) -> Option<Kind> {
    use Part::*;
    Some(match part {
        Script(fragment) => return fragment.zed().map(Into::into),
        Comment => Kind::LineComment,
        Shebang | Module => Kind::Directive,
        Import => Kind::Import,
        Reserved | Setting(true) => Kind::Keyword,
        ModuleName => Kind::Namespace,
        Binding | Alias | Name | Builtin => Kind::Variable,
        Attribute(true) => Kind::Attribute,
        Setting(false) | Attribute(false) => return None,
        RecipeName | PrivateRecipe | Dependency | Call | BuiltinCall => Kind::Function,
        Parameter => Kind::Parameter,
        Boolean => Kind::Boolean,
        Conditional => Kind::Conditional,
        Quoted(_) | External => Kind::String,
        Backtick => Kind::Special,
        Escape => Kind::Escape,
        InvalidNumber => Kind::Error,
        Bracket | InterpolationMark => Kind::Bracket,
        Comma => Kind::Delimiter,
        Optional | Assign | AttributeColon | RecipePrefix | RecipeColon | Variadic | Default
        | LinePrefix | Concat | Join | And | Or | Comparison | Operator => Kind::Operator,
        AliasTarget | Quiet | Suppress | QuoteStart(_) | Expansion | Interpolation
        | PrivateMarker | PrivateLabel | Code(_) => {
            return None;
        }
    })
}

// nefrob/vscode-just 0.10.2, syntaxes/just.tmLanguage.json.
fn vscode(_: Just, part: Part) -> Scopes {
    use Part::*;
    match part {
        Script(fragment) => fragment.vscode(),
        Code(Interpreter::Shell(_)) => &["source.shell"],
        Code(Interpreter::Python) => &["source.python"],
        Code(Interpreter::JavaScript) => &["source.js"],
        Code(Interpreter::TypeScript) => &["source.ts"],
        Code(Interpreter::Perl) => &["source.perl"],
        Code(Interpreter::Ruby) => &["source.ruby"],
        Code(Interpreter::Fish) => &["source.fish"],
        Code(Interpreter::PowerShell) => &["source.powershell"],
        Code(Interpreter::Unknown) => &[],
        Comment => &["comment.line.number-sign.just"],
        Shebang => &["comment.line.number-sign.shebang.just"],
        Reserved | Import | Module => &["keyword.other.reserved.just"],
        Optional => &["punctuation.optional.just"],
        ModuleName => &["variable.name.module.just"],
        Alias => &["variable.name.alias.just"],
        Binding | Setting(_) | AliasTarget => &["variable.other.just"],
        Assign => &["keyword.operator.assignment.just"],
        Attribute(_) => &["support.function.system.just"],
        AttributeColon => &["keyword.operator.attribute.end.just"],
        RecipePrefix | PrivateMarker => &["keyword.other.recipe.prefix.just"],
        RecipeName | PrivateLabel | Dependency | Call => &["entity.name.function.just"],
        RecipeColon => &["keyword.operator.recipe.end.just"],
        Parameter => &["variable.parameter.recipe.just"],
        Variadic => &["keyword.other.recipe.variadic.just"],
        Default => &["keyword.operator.default.just"],
        Quiet => &["keyword.operator.quiet.just"],
        Suppress => &["keyword.operator.error-suppression.just"],
        Boolean => &["constant.language.boolean.just"],
        Builtin => &["constant.language.const.just"],
        BuiltinCall => &["support.function.builtin.just"],
        Conditional => &["keyword.control.conditional.just"],
        Concat => &["keyword.operator.concat.just"],
        Join => &["keyword.operator.path-join.just"],
        And => &["keyword.operator.and.just"],
        Or => &["keyword.operator.or.just"],
        Comparison => &["keyword.operator.equality.just"],
        InvalidNumber => &["constant.numeric.just"],
        Quoted(q) | QuoteStart(q) => match (q.raw, q.triple) {
            (false, false) => &["string.quoted.double.just"],
            (false, true) => &["string.quoted.double.indented.just"],
            (true, false) => &["string.quoted.single.just"],
            (true, true) => &["string.quoted.single.indented.just"],
        },
        Expansion => &["constant.character.expanded.just"],
        Escape => &["constant.character.escape.just"],
        Backtick => &["string.interpolated.just"],
        Interpolation => &["string.interpolated.escaping.just"],
        InterpolationMark => &["string.interpolated.escape.just"],
        LinePrefix | PrivateRecipe | Bracket | Comma | Name | Operator | External => &[],
    }
}
