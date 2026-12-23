//! Map Rust-specific semantic kinds to theme roles. Standard LSP kinds
//! inherit the shared defaults unless Rust gives them a more specific role.

use crate::semantic::TokenKind;
use lumink_core::{SemanticFallback, SyntaxMode};

// Expand each role into the name-based metadata used by the theme binder.
// Referencing the legend variants keeps the names in sync with token emission.
macro_rules! defaults {
    (
        zed { $($($kind:ident)|+ => $styles:expr,)+ }
        vscode { $($scope:expr,)+ }
    ) => {
        &[
            $($(SemanticFallback::new(Some(TokenKind::$kind.name()), &[], $styles),)+)+
            $($scope,)+
        ]
    };
}

pub(super) const FALLBACKS: &[SemanticFallback] = defaults! {
    zed {
        BuiltinType | SelfTypeKeyword | TypeAlias | Union => &["type"],
        SelfKeyword => &["variable.special"],
        Const | ConstParameter | Static => &["constant"],
        Lifetime | Label => &["lifetime"],
        ProcMacro => &["function"],
        Attribute | BuiltinAttribute | Derive | DeriveHelper | ToolModule => &["attribute", "decorator"],

        Boolean => &["boolean"],
        Character => &["text.literal"],
        EscapeSequence | InvalidEscapeSequence => &["string.escape"],
        FormatSpecifier => &["string.special"],

        Angle | AttributeBracket | Brace | Bracket | Parenthesis => &["punctuation.bracket"],
        Arithmetic | Colon | Comma | Dot | MacroBang | Punctuation | Semicolon => &["punctuation"],
        Bitwise | Comparison | Logical => &["operator"],
    }
    vscode {
        // rust-lang.rust-analyzer 0.3.2971: contributes.semanticTokenScopes.
        SemanticFallback::vscode("attribute", &[], &["meta.attribute.rust"]),
        SemanticFallback::vscode("boolean", &[], &["constant.language.boolean.rust"]),
        SemanticFallback::vscode("builtinType", &[], &["support.type.primitive.rust"]),
        SemanticFallback::vscode("constParameter", &[], &["constant.other.caps.rust"]),
        SemanticFallback::vscode("enum", &[], &["entity.name.type.enum.rust"]),
        SemanticFallback::vscode(
            "formatSpecifier",
            &[],
            &["punctuation.section.embedded.rust"],
        ),
        SemanticFallback::vscode("function", &[], &["entity.name.function.rust"]),
        SemanticFallback::vscode("interface", &[], &["entity.name.type.trait.rust"]),
        SemanticFallback::vscode("keyword", &[], &["keyword.other.rust"]),
        SemanticFallback::vscode("keyword", &["controlFlow"], &["keyword.control.rust"]),
        SemanticFallback::vscode("lifetime", &[], &["storage.modifier.lifetime.rust"]),
        SemanticFallback::vscode("macroBang", &[], &["entity.name.function.macro.rust"]),
        SemanticFallback::vscode("method", &[], &["entity.name.function.rust"]),
        SemanticFallback::vscode("struct", &[], &["entity.name.type.struct.rust"]),
        SemanticFallback::vscode("typeAlias", &[], &["entity.name.type.declaration.rust"]),
        SemanticFallback::vscode("union", &[], &["entity.name.type.union.rust"]),
        SemanticFallback::vscode("variable", &[], &["variable.other.rust"]),
        SemanticFallback::vscode("variable", &["constant"], &["variable.other.constant.rust"]),
        SemanticFallback {
            syntax: SyntaxMode::Vscode,
            ..SemanticFallback::new(None, &["mutable"], &["markup.underline"])
        },
    }
};
