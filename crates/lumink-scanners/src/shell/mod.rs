//! Bourne shell syntax. Keep command position, quoting and expansion rules
//! in one scanner. Dialects select extensions without a second token pass.

mod scan;
mod vscode;
mod zed;

use crate::projection::Scopes;
use scan::scan;
use vscode::vscode;
use zed::zed;

crate::languages! {
    /// Syntax highlighters for the Bourne shell family.
    ///
    /// These recognize common shell syntax without running commands, resolving
    /// names, tracking shell options or interpreting embedded programs.
    pub(crate) enum ShellDialect {
        /// Portable shell commands and expansions.
        sh::Sh,
        /// Bash extensions including arrays, process substitution and double tests.
        bash::Bash,
        /// Zsh extensions including parameter flags and Zsh-specific builtins.
        zsh::Zsh,
        /// KornShell, including ksh93 compound variables and command groups.
        ksh::Ksh,
        /// Bash Automated Testing System test files and their Bash bodies.
        bats::Bats,
        /// Prompted shell transcripts. Only commands are scanned as shell code.
        shellsession::ShellSession,
    }
}

// Host-specific names follow the ordinary shell captures. Translate the
// shared variants by name so their numeric IDs stay local to each language.
macro_rules! captures {
    (@define [$($common:tt)*]) => {
        $crate::captures! { $($common)* }
    };
    (@define [$($kind:ident => $name:literal,)*] $($extra:tt)+) => {
        $crate::captures! { $($kind => $name,)* $($extra)+ }

        impl From<$crate::shell::Kind> for Kind {
            fn from(kind: $crate::shell::Kind) -> Self {
                match kind {
                    $($crate::shell::Kind::$kind => Self::$kind,)*
                }
            }
        }
    };
    ($($extra:tt)*) => {
        $crate::shell::captures! {
            @define [
                String => "string",
                Variable => "variable",
                Keyword => "keyword",
                Control => "keyword.control",
                Comment => "comment",
                Directive => "keyword.directive",
                Function => "function",
                Number => "number",
                Regex => "string.regex",
                Embedded => "embedded",
                Operator => "operator",
                Test => "keyword.operator",
                Delimiter => "punctuation.delimiter",
                Bracket => "punctuation.bracket",
                Special => "punctuation.special",
                Constant => "constant",
                SpecialVariable => "variable.special",
                BuiltinFunction => "function.builtin",
                SpecialString => "string.special",
            ]
            $($extra)*
        }
    };
}
pub(crate) use captures;

captures!();

fn root(shell: ShellDialect) -> Scopes {
    match shell {
        ShellDialect::Bats => &["source.shell.bats"],
        ShellDialect::ShellSession => &["text.shell-session"],
        _ => &["source.shell"],
    }
}

#[derive(Clone, Copy)]
enum Variable {
    Name,
    Bats,
    Digit,
    At,
    Special,
}

#[derive(Clone, Copy)]
enum Modifier {
    Export,
    Local,
    Declare,
    Typeset,
    Readonly,
    KshType,
}

#[derive(Clone, Copy, PartialEq)]
enum Control {
    If,
    Then,
    Else,
    Elif,
    Fi,
    While,
    Until,
    Do,
    Done,
    LoopEnd,
    For,
    Select,
    In,
    Case,
    Esac,
    Repeat,
    Namespace,
}

#[derive(Clone, Copy, PartialEq)]
enum Quote {
    Single,
    Double,
    Ansi,
}

#[derive(Clone, Copy, PartialEq)]
enum Substitution {
    Command,
    Braced,
    Process,
    Backtick,
}

#[derive(Clone, Copy)]
enum Part {
    PromptPrefix,
    Prompt,
    Input,
    Output,

    TestKeyword,
    TestMarker,
    TestName,
    Hook,
    Helper,
    Assertion,
    BuiltinName,
    FixtureName,

    Comment,
    CommentMarker,
    Shebang,
    ShebangMarker,

    Statement,
    Command,
    EnvCommand,
    CommandName,
    UnsetName,
    UnsetTarget,
    Builtin,
    Unset,
    Return,
    Break,
    Continue,
    Argument,
    Word,
    NumericWord,
    Unquoted,
    UnquotedFragment,
    UnquotedNumber,
    DeclarationValue,
    DeclarationFlag,
    BareArgument,
    ArgumentFragment,
    Option,
    OptionDash,
    OptionName,
    Wildcard,
    Number,
    ArgumentNumber,
    ArithmeticNumber,
    Escape,
    AnsiEscape,
    Continuation,

    Assignment,
    Declaration,
    Modifier(Modifier),
    AssignName,
    Assign,
    AddAssign,
    ArrayBracket,
    ArrayAccess,
    ArrayKey,
    ArrayNumber,
    Function,
    FunctionKeyword,
    FunctionName,
    FunctionParen,
    FunctionBody,
    FunctionBrace,

    IfBlock,
    WhileBlock,
    ForHeader,
    ForArithmetic,
    ForName,
    SelectBlock,
    SelectName,
    Case,
    CasePattern,
    CaseBody,
    CaseClose,
    CaseDefault,
    CaseAlternative,
    CaseStar,
    CaseQuestion,
    CaseWord,
    CaseEnd,
    Control(Control),
    Group,
    GroupBrace,
    Parens,
    Paren,
    Pipe,
    Background,
    And,
    Or,
    Semicolon,
    Operator,
    Redirect,
    Descriptor(u8),
    DuplicatedDescriptor,
    HereString,
    HereDoc(bool),
    HereDocStart,
    HereDocQuote,
    HereDocName,
    HereDocBody { quoted: bool, strip: bool },

    Quoted(Quote),
    OpenQuote,
    CloseQuote,
    ExpansionOperator,
    ExpansionBracket,
    Dollar(Variable),
    Variable(Variable),
    Parameter,
    ParameterOpen,
    ParameterDollar(bool),
    ParameterBrace(bool, bool),
    ParameterBody,
    ParameterOp,
    ParameterDefault,
    ParameterIndex,
    ParameterAll,
    ParameterPattern,
    ParameterWord,
    Substitution(Substitution),
    SubstitutionDelimiter(Substitution, bool),
    Arithmetic,
    ArithmeticDelimiter,
    ArithmeticExpansion(bool),
    ArithmeticOp,
    ArithmeticSemicolon,
    Test,
    TestBracket,
    TestOperator,
    Comparison,
    Match,
    Regex,
}

#[cfg(any(feature = "dockerfile", feature = "just", feature = "makefile"))]
mod recipe;
#[cfg(any(feature = "makefile", feature = "dockerfile"))]
pub(crate) use recipe::script;
#[cfg(any(feature = "dockerfile", feature = "just", feature = "makefile"))]
pub(crate) use recipe::{Edit, Fragment, script_with};
