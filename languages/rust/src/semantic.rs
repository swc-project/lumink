//! Match rust-analyzer's LSP projection with `augmentsSyntaxTokens = true`.
//!
//! The projection follows rust-analyzer's `lsp/to_proto.rs`. Lexical highlights
//! with modifiers remain semantic tokens, and multiline highlights split at line boundaries.

use lumink_core::{ByteRange, Legend, SemanticToken, TokenTypeId};
use ra_ap_ide::{
    HighlightConfig, HlMod, HlOperator, HlPunct, HlRange, HlTag, RaFixtureConfig, SymbolKind,
};

pub(super) const LEGEND: Legend = Legend {
    token_types: TOKEN_TYPES,
    token_modifiers: TOKEN_MODIFIERS,
};

vocabulary!(
    #[expect(dead_code, reason = "The upstream legend reserves types its highlighter does not emit.")]
    pub(super) TokenKind, TOKEN_TYPES, {
    Comment => "comment",
    Decorator => "decorator",
    EnumMember => "enumMember",
    Enum => "enum",
    Function => "function",
    Interface => "interface",
    Keyword => "keyword",
    Macro => "macro",
    Method => "method",
    Namespace => "namespace",
    Number => "number",
    Operator => "operator",
    Parameter => "parameter",
    Property => "property",
    String => "string",
    Struct => "struct",
    TypeParameter => "typeParameter",
    Variable => "variable",
    Type => "type",
    Label => "label",
    Angle => "angle",
    Arithmetic => "arithmetic",
    AttributeBracket => "attributeBracket",
    Attribute => "attribute",
    Bitwise => "bitwise",
    Boolean => "boolean",
    Brace => "brace",
    Bracket => "bracket",
    BuiltinAttribute => "builtinAttribute",
    BuiltinType => "builtinType",
    Character => "character",
    Colon => "colon",
    Comma => "comma",
    Comparison => "comparison",
    ConstParameter => "constParameter",
    Const => "const",
    DeriveHelper => "deriveHelper",
    Derive => "derive",
    Dot => "dot",
    EscapeSequence => "escapeSequence",
    FormatSpecifier => "formatSpecifier",
    Generic => "generic",
    InvalidEscapeSequence => "invalidEscapeSequence",
    Lifetime => "lifetime",
    Logical => "logical",
    MacroBang => "macroBang",
    Negation => "negation",
    Parenthesis => "parenthesis",
    ProcMacro => "procMacro",
    Punctuation => "punctuation",
    SelfKeyword => "selfKeyword",
    SelfTypeKeyword => "selfTypeKeyword",
    Semicolon => "semicolon",
    Static => "static",
    ToolModule => "toolModule",
    TypeAlias => "typeAlias",
    Union => "union",
    UnresolvedReference => "unresolvedReference",
});

impl TokenKind {
    pub(super) const fn name(self) -> &'static str {
        TOKEN_TYPES[self as usize]
    }
}

vocabulary!(Modifier, TOKEN_MODIFIERS, {
    Async => "async",
    Documentation => "documentation",
    Declaration => "declaration",
    Static => "static",
    DefaultLibrary => "defaultLibrary",
    Deprecated => "deprecated",
    Associated => "associated",
    Attribute => "attribute",
    Callable => "callable",
    Constant => "constant",
    Consuming => "consuming",
    ControlFlow => "controlFlow",
    CrateRoot => "crateRoot",
    Injected => "injected",
    IntraDocLink => "intraDocLink",
    Library => "library",
    Macro => "macro",
    Mutable => "mutable",
    ProcMacro => "procMacro",
    Public => "public",
    Reference => "reference",
    Trait => "trait",
    Unsafe => "unsafe",
});

pub(super) fn highlight_config() -> HighlightConfig<'static> {
    HighlightConfig {
        strings: true,
        comments: true,
        punctuation: true,
        specialize_punctuation: true,
        operator: true,
        specialize_operator: true,
        inject_doc_comment: true,
        macro_bang: true,
        syntactic_name_ref_highlighting: false,
        // Keep fixture strings as literals and avoid embedding MiniCore's test source.
        ra_fixture: RaFixtureConfig {
            disable_ra_fixture: true,
            minicore: ra_ap_ide_db::MiniCore::new(""),
        },
    }
}

pub(super) fn collect(source: &str, highlights: Vec<HlRange>) -> Vec<SemanticToken> {
    let mut tokens = Vec::new();
    for highlight in highlights {
        let value = highlight.highlight;
        if value.is_empty() || (value.mods.is_empty() && is_lexical(value.tag)) {
            continue;
        }
        let (kind, extra) = token_type(value.tag);
        let modifiers = value
            .mods
            .iter()
            .fold(extra, |bits, modifier| bits | modifier_bit(modifier));
        let mut start = u32::from(highlight.range.start());
        for line in source[highlight.range].split_inclusive('\n') {
            // The server normalizes CRLF before analysis. Preserve original
            // bytes here while excluding either spelling of the line ending.
            let mut end = start as usize + line.len();
            if source.as_bytes()[..end].ends_with(b"\n") {
                end -= 1;
            }
            // Native line-comment ranges exclude LF but can retain its CR.
            // Test the original line boundary, including when LF lies just
            // beyond the highlight's range.
            if source.as_bytes()[..end].ends_with(b"\r")
                && source.as_bytes().get(end) == Some(&b'\n')
            {
                end -= 1;
            }
            let length = end as u32 - start;
            if length != 0 {
                tokens.push(SemanticToken {
                    range: ByteRange {
                        start,
                        end: start + length,
                    },
                    kind: TokenTypeId(kind as u32),
                    modifiers,
                });
            }
            start += line.len() as u32;
        }
    }
    tokens
}

fn is_lexical(tag: HlTag) -> bool {
    matches!(
        tag,
        HlTag::BoolLiteral
            | HlTag::ByteLiteral
            | HlTag::CharLiteral
            | HlTag::Comment
            | HlTag::Keyword
            | HlTag::NumericLiteral
            | HlTag::Operator(_)
            | HlTag::Punctuation(_)
            | HlTag::StringLiteral
            | HlTag::None
    )
}

fn token_type(tag: HlTag) -> (TokenKind, u32) {
    let kind = match tag {
        HlTag::Symbol(symbol) => match symbol {
            SymbolKind::Attribute => TokenKind::Decorator,
            SymbolKind::Derive => TokenKind::Derive,
            SymbolKind::DeriveHelper => TokenKind::DeriveHelper,
            SymbolKind::CrateRoot => {
                return (TokenKind::Namespace, 1 << Modifier::CrateRoot as u32);
            }
            SymbolKind::Module => TokenKind::Namespace,
            SymbolKind::Impl | SymbolKind::TypeAlias => TokenKind::TypeAlias,
            SymbolKind::Field => TokenKind::Property,
            SymbolKind::TypeParam => TokenKind::TypeParameter,
            SymbolKind::ConstParam => TokenKind::ConstParameter,
            SymbolKind::LifetimeParam => TokenKind::Lifetime,
            SymbolKind::Label => TokenKind::Label,
            SymbolKind::ValueParam => TokenKind::Parameter,
            SymbolKind::SelfParam => TokenKind::SelfKeyword,
            SymbolKind::SelfType => TokenKind::SelfTypeKeyword,
            SymbolKind::Local => TokenKind::Variable,
            SymbolKind::Method => TokenKind::Method,
            SymbolKind::Function => TokenKind::Function,
            SymbolKind::Const => TokenKind::Const,
            SymbolKind::Static => TokenKind::Static,
            SymbolKind::Struct => TokenKind::Struct,
            SymbolKind::Enum => TokenKind::Enum,
            SymbolKind::Variant => TokenKind::EnumMember,
            SymbolKind::Union => TokenKind::Union,
            SymbolKind::Trait => TokenKind::Interface,
            SymbolKind::Macro => TokenKind::Macro,
            SymbolKind::ProcMacro => TokenKind::ProcMacro,
            SymbolKind::BuiltinAttr => TokenKind::BuiltinAttribute,
            SymbolKind::ToolModule => TokenKind::ToolModule,
            SymbolKind::InlineAsmRegOrRegClass => TokenKind::Keyword,
        },
        HlTag::AttributeBracket => TokenKind::AttributeBracket,
        HlTag::BoolLiteral => TokenKind::Boolean,
        HlTag::BuiltinType => TokenKind::BuiltinType,
        HlTag::ByteLiteral | HlTag::NumericLiteral => TokenKind::Number,
        HlTag::CharLiteral => TokenKind::Character,
        HlTag::Comment => TokenKind::Comment,
        HlTag::EscapeSequence => TokenKind::EscapeSequence,
        HlTag::InvalidEscapeSequence => TokenKind::InvalidEscapeSequence,
        HlTag::FormatSpecifier => TokenKind::FormatSpecifier,
        HlTag::Keyword => TokenKind::Keyword,
        HlTag::None => TokenKind::Generic,
        HlTag::Operator(operator) => match operator {
            HlOperator::Bitwise => TokenKind::Bitwise,
            HlOperator::Arithmetic => TokenKind::Arithmetic,
            HlOperator::Logical => TokenKind::Logical,
            HlOperator::Negation => TokenKind::Negation,
            HlOperator::Comparison => TokenKind::Comparison,
            HlOperator::Other => TokenKind::Operator,
        },
        HlTag::StringLiteral => TokenKind::String,
        HlTag::UnresolvedReference => TokenKind::UnresolvedReference,
        HlTag::Punctuation(punctuation) => match punctuation {
            HlPunct::Bracket => TokenKind::Bracket,
            HlPunct::Brace => TokenKind::Brace,
            HlPunct::Parenthesis => TokenKind::Parenthesis,
            HlPunct::Angle => TokenKind::Angle,
            HlPunct::Comma => TokenKind::Comma,
            HlPunct::Dot => TokenKind::Dot,
            HlPunct::Colon => TokenKind::Colon,
            HlPunct::Semi => TokenKind::Semicolon,
            HlPunct::Other => TokenKind::Punctuation,
            HlPunct::MacroBang => TokenKind::MacroBang,
        },
    };
    (kind, 0)
}

fn modifier_bit(modifier: HlMod) -> u32 {
    let index = match modifier {
        HlMod::Async => Modifier::Async,
        HlMod::Documentation => Modifier::Documentation,
        HlMod::Definition => Modifier::Declaration,
        HlMod::Static => Modifier::Static,
        HlMod::DefaultLibrary => Modifier::DefaultLibrary,
        HlMod::Deprecated => Modifier::Deprecated,
        HlMod::Associated => Modifier::Associated,
        HlMod::Attribute => Modifier::Attribute,
        HlMod::Callable => Modifier::Callable,
        HlMod::Const => Modifier::Constant,
        HlMod::Consuming => Modifier::Consuming,
        HlMod::ControlFlow => Modifier::ControlFlow,
        HlMod::CrateRoot => Modifier::CrateRoot,
        HlMod::Injected => Modifier::Injected,
        HlMod::IntraDocLink => Modifier::IntraDocLink,
        HlMod::Library => Modifier::Library,
        HlMod::Macro => Modifier::Macro,
        HlMod::Mutable => Modifier::Mutable,
        HlMod::ProcMacro => Modifier::ProcMacro,
        HlMod::Public => Modifier::Public,
        HlMod::Reference => Modifier::Reference,
        HlMod::Trait => Modifier::Trait,
        HlMod::Unsafe => Modifier::Unsafe,
    };
    1 << index as u32
}
