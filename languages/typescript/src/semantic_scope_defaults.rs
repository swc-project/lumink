//! TextMate scope fallbacks for semantic tokens, selected by dialect.
use lumink_core::SemanticFallback;

macro_rules! defaults {
    ($name:ident, $suffix:literal, $library:literal) => {
        pub(super) const $name: &[SemanticFallback] = &[
            SemanticFallback::vscode(
                "property",
                &[],
                &[concat!("variable.other.property.", $suffix)],
            ),
            SemanticFallback::vscode(
                "property",
                &["readonly"],
                &[concat!("variable.other.constant.property.", $suffix)],
            ),
            SemanticFallback::vscode(
                "variable",
                &[],
                &[concat!("variable.other.readwrite.", $suffix)],
            ),
            SemanticFallback::vscode(
                "variable",
                &["readonly"],
                &[concat!("variable.other.constant.object.", $suffix)],
            ),
            SemanticFallback::vscode(
                "function",
                &[],
                &[concat!("entity.name.function.", $suffix)],
            ),
            SemanticFallback::vscode(
                "namespace",
                &[],
                &[concat!("entity.name.type.module.", $suffix)],
            ),
            SemanticFallback::vscode(
                "variable",
                &["defaultLibrary"],
                &[concat!("support.variable.", $library)],
            ),
            SemanticFallback::vscode(
                "function",
                &["defaultLibrary"],
                &[concat!("support.function.", $library)],
            ),
        ];
    };
}
defaults!(TYPESCRIPT, "ts", "ts");
defaults!(TSX, "tsx", "tsx");
defaults!(JAVASCRIPT, "js", "js");
defaults!(JSX, "jsx", "js");
