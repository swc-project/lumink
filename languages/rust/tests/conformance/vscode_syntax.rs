use std::{fs, path::Path};

use lumink_core::{
    Mode, PositionEncoding, SyntaxMode, encode_semantic_tokens, tokenize_with_syntax,
};
use lumink_language_rust::Rust;

#[test]
fn complete_textmate_stacks_for_each_input() {
    for group in ["", "syntax"] {
        for input in
            lumink_test_support::fixtures::inputs(env!("CARGO_MANIFEST_DIR"), group, &["rs"])
        {
            lumink_test_support::textmate::compare_input(&input, &mut Rust);
        }
    }
}

fn check_semantics(path: &Path) {
    if path.is_dir() {
        for entry in fs::read_dir(path).unwrap() {
            check_semantics(&entry.unwrap().path());
        }
        return;
    }
    if path.extension().is_none_or(|extension| extension != "rs") {
        return;
    }
    let source = fs::read_to_string(path).unwrap();
    for mode in [Mode::Combined, Mode::SemanticOnly] {
        let zed = tokenize_with_syntax(&mut Rust, &source, mode, SyntaxMode::Zed).unwrap();
        let vscode = tokenize_with_syntax(&mut Rust, &source, mode, SyntaxMode::Vscode).unwrap();
        assert_eq!(
            zed.semantic_tokens(),
            vscode.semantic_tokens(),
            "{} {mode:?}",
            path.display()
        );
        for encoding in [PositionEncoding::Utf8, PositionEncoding::Utf16] {
            assert_eq!(
                encode_semantic_tokens(&zed, encoding),
                encode_semantic_tokens(&vscode, encoding),
                "{} {mode:?} {encoding:?}",
                path.display()
            );
        }
    }
}

#[test]
fn preserves_raw_and_lsp_semantics_in_both_modes_for_every_rust_fixture() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/inputs");
    check_semantics(&root);
}
