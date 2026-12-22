use std::{fs, path::Path};

use lumink_core::{
    Language, Mode, PositionEncoding, SyntaxMode, TokenStreams, encode_semantic_tokens,
    tokenize_with_syntax,
};
use lumink_language_lua::{Lua, LuaVersion};
use lumink_parser_lua::span_text;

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
    for version in LuaVersion::ALL {
        let mut language = Lua::new(version);
        let [zed, vscode] = super::support::check_modes(&path.to_string_lossy(), &source, version);
        let semantic_only = tokenize_with_syntax(
            &mut language,
            &source,
            Mode::SemanticOnly,
            SyntaxMode::Vscode,
        )
        .unwrap();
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

#[test]
fn vscode_uses_the_first_separator_when_resolving_a_name() {
    let source = "print = function() end; rawlen(t); math.abs(x); obj : method [[ok]]";
    for mode in [Mode::SyntaxOnly, Mode::Combined] {
        let TokenStreams::Vscode { syntax, .. } = Lua::default()
            .collect_vscode_tokens(source, mode)
            .unwrap()
            .unwrap()
        else {
            unreachable!()
        };
        for (text, scope) in [
            ("print", "entity.name.function.lua"),
            ("=", "keyword.operator.lua"),
            ("rawlen", "support.function.lua"),
            ("math.abs", "support.function.library.lua"),
            ("obj", "entity.name.class.lua"),
            ("method", "support.function.any-method.lua"),
        ] {
            assert!(
                syntax
                    .runs()
                    .any(|(span, stack)| span_text(source, span) == text && stack.contains(scope)),
                "{mode:?} {text} {scope}"
            );
        }
    }
}
