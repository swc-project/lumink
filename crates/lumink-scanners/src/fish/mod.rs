//! Fish has command-position keywords, bare command substitutions, and list
//! slices. Both editors receive the same nested regions, with different leaves.

mod scan;

use crate::projection::{Scopes, Sink};
use scan::scan;

crate::languages! {
    /// Fish shell scripts, including interactive command lines.
    struct Fish => "fish";
}

#[derive(Clone, Copy)]
enum Escape {
    Quoted,
    Bare,
    Octal,
    Control,
    HexAscii,
    HexByte,
    Unicode16,
    Unicode32,
}

#[derive(Clone, Copy)]
enum Variable {
    Builtin,
    Other,
}

#[derive(Clone, Copy)]
enum Part {
    Word,
    Command,
    ControlCommand,
    Keyword,
    Return,
    ReturnWord,
    WordOperator,
    Operator,
    Bracket,
    Constant,
    OptionName,
    Number,
    Pipe,
    Background,
    Semicolon,
    Redirect,
    RedirectMarker,
    Target,
    Glob,
    SingleQuoted,
    DoubleQuoted,
    OpenQuote,
    CloseQuote,
    Escape(Escape),
    Variable(Variable),
    SlicedName(Variable),
    Indirect,
    Dollar,
    Slice { quoted: bool },
    OutputSlice,
    OpenSlice,
    CloseSlice,
    Subshell,
    SubshellDollar,
    OpenSubshell,
    CloseSubshell,
    Comment,
    Hash,
}

crate::captures! {
    Primary => "primary",
    Function => "function",
    Keyword => "keyword",
    Operator => "operator",
    Constant => "constant",
    Number => "number",
    Bracket => "punctuation.bracket",
    Special => "punctuation.special",
    Variable => "variable.special",
    String => "string",
    Escape => "string.escape",
    Comment => "comment",
}

// hasit/zed-fish, languages/fish/highlights.scm (0.1.0). Keep @primary
// underneath @function and @constant, including inside quoted substitutions.
fn zed(_: Fish, part: Part) -> Option<Kind> {
    Some(match part {
        Part::Word => Kind::Primary,
        Part::Command | Part::ControlCommand => Kind::Function,
        Part::Keyword | Part::Return | Part::Pipe | Part::Background | Part::Semicolon => {
            Kind::Keyword
        }
        Part::WordOperator | Part::Operator | Part::Redirect | Part::Glob => Kind::Operator,
        Part::Bracket => Kind::Bracket,
        Part::Constant => Kind::Constant,
        Part::Number => Kind::Number,
        Part::SingleQuoted | Part::DoubleQuoted => Kind::String,
        Part::Escape(_) => Kind::Escape,
        Part::Variable(_) | Part::Indirect | Part::Slice { .. } => Kind::Variable,
        Part::SubshellDollar => Kind::Special,
        Part::Comment => Kind::Comment,
        Part::ReturnWord
        | Part::OptionName
        | Part::RedirectMarker
        | Part::Target
        | Part::OpenQuote
        | Part::CloseQuote
        | Part::SlicedName(_)
        | Part::Dollar
        | Part::OpenSlice
        | Part::CloseSlice
        | Part::Subshell
        | Part::OutputSlice
        | Part::OpenSubshell
        | Part::CloseSubshell
        | Part::Hash => return None,
    })
}

fn root(_: Fish) -> Scopes {
    &["source.fish"]
}

// bmalehorn/vscode-fish, syntaxes/fish.tmLanguage.json (1.0.49).
fn vscode(_: Fish, part: Part) -> Scopes {
    match part {
        Part::Command => &["support.function.command.fish"],
        Part::Keyword | Part::ControlCommand | Part::ReturnWord | Part::WordOperator => {
            &["keyword.control.fish"]
        }
        Part::OptionName => &["source.option.fish"],
        Part::Pipe => &["keyword.operator.pipe.fish"],
        Part::Background => &["keyword.operator.background.fish"],
        Part::RedirectMarker => &["keyword.operator.redirect.fish"],
        Part::Target => &["keyword.operator.redirect.target.fish"],
        Part::Glob => &["keyword.operator.glob.fish"],
        Part::SingleQuoted => &["string.quoted.single.fish"],
        Part::DoubleQuoted => &["string.quoted.double.fish"],
        Part::OpenQuote => &["punctuation.definition.string.begin.fish"],
        Part::CloseQuote => &["punctuation.definition.string.end.fish"],
        Part::Escape(Escape::Quoted) => &["constant.character.escape.fish"],
        Part::Escape(Escape::Bare) => &["constant.character.escape.string.fish"],
        Part::Escape(Escape::Octal) => &["constant.character.escape.octal.fish"],
        Part::Escape(Escape::Control) => &["constant.character.escape.control.fish"],
        Part::Escape(Escape::HexAscii) => &["constant.character.escape.hex-ascii.fish"],
        Part::Escape(Escape::HexByte) => &["constant.character.escape.hex-byte.fish"],
        Part::Escape(Escape::Unicode16) => &["constant.character.escape.unicode-16-bit.fish"],
        Part::Escape(Escape::Unicode32) => &["constant.character.escape.unicode-32-bit.fish"],
        Part::Variable(kind) | Part::SlicedName(kind) => match kind {
            Variable::Builtin => &["variable.language.fish"],
            Variable::Other => &["variable.other.normal.fish"],
        },
        Part::Dollar => &["punctuation.definition.variable.fish"],
        Part::Slice { quoted: false } | Part::OutputSlice => {
            &["meta.embedded.slice.fish", "variable.interpolation.fish"]
        }
        Part::Slice { quoted: true } => &[
            "meta.embedded.slice.fish",
            "variable.interpolation.string.fish",
        ],
        Part::OpenSlice => &["punctuation.definition.slice.begin.fish"],
        Part::CloseSlice => &["punctuation.definition.slice.end.fish"],
        Part::Subshell => &["meta.embedded.subshell.fish"],
        Part::OpenSubshell => &["punctuation.definition.subshell.begin.fish"],
        Part::CloseSubshell => &["punctuation.definition.subshell.end.fish"],
        Part::Comment => &["comment.line.number-sign.fish"],
        Part::Hash => &["punctuation.definition.comment.fish"],
        Part::Word
        | Part::Return
        | Part::Operator
        | Part::Bracket
        | Part::Constant
        | Part::Number
        | Part::Semicolon
        | Part::Redirect
        | Part::Indirect
        | Part::SubshellDollar => &[],
    }
}
