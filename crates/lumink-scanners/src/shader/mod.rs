//! GLSL and HLSL share C-style tokens and logical preprocessor lines.
//! Keep the spelling of a word alongside its local use. A vector constructor
//! is a call in the Zed queries and a type in the TextMate grammars.

mod scan;
mod vscode;
mod words;

use crate::projection::Scopes;
use scan::scan;
use vscode::vscode;
use words::Word;

crate::languages! {
    /// Shader syntax, without macro expansion, conditional evaluation or type lookup.
    enum Shader {
        /// OpenGL and Vulkan GLSL, including layout and precision qualifiers.
        glsl::Glsl,
        /// High Level Shader Language, including resource bindings and semantics.
        hlsl::Hlsl,
    }
}

fn root(lang: Shader) -> Scopes {
    match lang {
        Shader::Glsl => &["source.glsl"],
        Shader::Hlsl => &["source.hlsl"],
    }
}

// Both TextMate grammars tokenize replacement lists. The Zed queries
// leave preproc_arg opaque but expose macro names and formal parameters.
#[derive(Clone, Copy)]
struct Part<'s> {
    role: Role<'s>,
    replacement: bool,
}

#[derive(Clone, Copy)]
enum Role<'s> {
    Word(&'s str, Word, Use),
    Identifier,
    Property,
    Constant,
    Symbol(&'s str),
    Directive,
    DirectiveLine,
    Defined,
    SystemPath,
    Number,
    Magnitude { hex: bool },
    Sign,
    String,
    Character,
    Escape,
    LineComment,
    BlockComment,
    LineMarker,
    BlockBegin,
    BlockEnd,
}

#[derive(Clone, Copy, PartialEq)]
enum Use {
    Plain,
    TypeName,
    Field,
    Member,
    Semantic,
    Function,
    Prototype,
    MacroFunction,
    PreprocessorName,
}

crate::captures! {
    Keyword => "keyword",
    FunctionKeyword => "keyword.function",
    Qualifier => "type.qualifier",
    Storage => "storageclass",
    Operator => "operator",
    Bracket => "punctuation.bracket",
    Type => "type",
    Variable => "variable",
    Builtin => "variable.builtin",
    Property => "property",
    Function => "function",
    Macro => "function.special",
    Constant => "constant",
    Boolean => "boolean",
    Number => "number",
    String => "string",
    Comment => "comment",
}

// Zed extensions/glsl 0.2.5 and igordreher/zed-hlsl 0.0.1,
// languages/{glsl,hlsl}/highlights.scm. Both keep an identifier capture
// underneath a function capture, but differ on fields and punctuation.
fn zed(lang: Shader, part: Part<'_>) -> Option<Kind> {
    if part.replacement && !matches!(part.role, Role::BlockComment) {
        return None;
    }
    let glsl = lang == Shader::Glsl;
    Some(match part.role {
        Role::Directive if glsl => Kind::Keyword,
        Role::Number => Kind::Number,
        Role::Character if glsl => Kind::Number,
        Role::SystemPath if glsl => Kind::String,
        Role::String => Kind::String,
        Role::BlockComment | Role::LineComment => Kind::Comment,
        Role::Identifier => Kind::Variable,
        Role::Property => Kind::Property,
        Role::Constant => Kind::Constant,
        Role::Symbol("(" | ")" | "{" | "}" | "[" | "]") if !glsl => Kind::Bracket,
        Role::Symbol(
            "--" | "-" | "-=" | "->" | "=" | "!=" | "*" | "&" | "&&" | "+" | "++" | "+=" | "<"
            | "==" | ">" | "||" | "." | ";",
        ) if glsl => Kind::Operator,
        Role::Word(_, _, Use::Function) => Kind::Function,
        Role::Word(_, _, Use::MacroFunction) if glsl => Kind::Macro,
        Role::Word(_, _, Use::MacroFunction | Use::PreprocessorName | Use::Prototype) => {
            Kind::Variable
        }
        Role::Word(_, _, Use::TypeName | Use::Semantic) => Kind::Type,
        Role::Word(_, _, Use::Member) => Kind::Property,
        Role::Word(_, _, Use::Field) if glsl => Kind::Property,
        Role::Word(text, word, Use::Plain) => match word {
            Word::Type(_) | Word::Buffer => Kind::Type,
            // GLSL 4.60 §6.4 calls discard a jump keyword. The C grammar
            // underlying this query can parse it as a bare identifier.
            Word::Structure | Word::Keyword | Word::Flow => Kind::Keyword,
            Word::Qualifier if glsl && text == "volatile" => Kind::Keyword,
            Word::Bool if !glsl => Kind::Boolean,
            Word::Precision | Word::Qualifier if glsl => Kind::Qualifier,
            Word::Extension => Kind::Storage,
            Word::Subroutine => Kind::FunctionKeyword,
            Word::Qualifier
                if matches!(
                    text,
                    "in" | "out" | "inout" | "uniform" | "inline" | "extern"
                ) =>
            {
                Kind::Keyword
            }
            Word::Builtin => Kind::Builtin,
            Word::Name => Kind::Variable,
            _ => return None,
        },
        _ => return None,
    })
}
