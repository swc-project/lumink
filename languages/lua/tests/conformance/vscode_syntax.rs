use std::{fs, path::Path};

use lumink_core::{
    Mode, PositionEncoding, SyntaxMode, encode_semantic_tokens, tokenize_with_syntax,
};
use lumink_language_lua::{Lua, LuaVersion};

#[test]
fn complete_textmate_stacks_for_each_input() {
    for group in ["", "syntax"] {
        for input in
            lumink_test_support::fixtures::inputs(env!("CARGO_MANIFEST_DIR"), group, &["lua"])
        {
            lumink_test_support::textmate::compare_input(
                &input,
                &mut crate::support::language(&input.name),
            );
        }
    }
}

fn parity(path: &Path) {
    if path.is_dir() {
        for entry in fs::read_dir(path).unwrap() {
            parity(&entry.unwrap().path());
        }
        return;
    }
    if path.extension().is_none_or(|extension| extension != "lua") {
        return;
    }
    let source = fs::read_to_string(path).unwrap();
    for version in [
        LuaVersion::Lua51,
        LuaVersion::Lua52,
        LuaVersion::Lua53,
        LuaVersion::Lua54,
        LuaVersion::LuaJit,
    ] {
        let mut language = Lua::new(version);
        let zed =
            tokenize_with_syntax(&mut language, &source, Mode::Combined, SyntaxMode::Zed).unwrap();
        let vscode =
            tokenize_with_syntax(&mut language, &source, Mode::Combined, SyntaxMode::Vscode)
                .unwrap();
        let semantic_only = tokenize_with_syntax(
            &mut language,
            &source,
            Mode::SemanticOnly,
            SyntaxMode::Vscode,
        )
        .unwrap();
        assert_eq!(
            zed.semantic_tokens(),
            vscode.semantic_tokens(),
            "{} {version:?}",
            path.display()
        );
        assert_eq!(
            semantic_only.semantic_tokens(),
            vscode.semantic_tokens(),
            "{} {version:?}",
            path.display()
        );
        assert!(semantic_only.vscode_syntax().is_none());
        for encoding in [PositionEncoding::Utf8, PositionEncoding::Utf16] {
            assert_eq!(
                encode_semantic_tokens(&zed, encoding),
                encode_semantic_tokens(&vscode, encoding),
                "{} {version:?}",
                path.display()
            );
        }
    }
}

#[test]
fn syntax_selection_preserves_raw_and_lsp_semantics_for_every_fixture_and_version() {
    parity(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/inputs"));
}
