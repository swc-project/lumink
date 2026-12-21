use std::{fs, path::Path};

use lumink_core::{
    ByteRange, Mode, PositionEncoding, SyntaxMode, encode_semantic_tokens, tokenize_semantic,
    tokenize_with_syntax,
};
use lumink_language_go::Go;

fn check_reference(source: &str, reference: &str) {
    let document =
        tokenize_with_syntax(&mut Go, source, Mode::Combined, SyntaxMode::Vscode).unwrap();
    lumink_test_support::textmate::assert_scopes("Go", &document, reference);
}

#[test]
fn complete_textmate_stacks_for_each_input() {
    for group in ["", "syntax"] {
        for input in
            lumink_test_support::fixtures::inputs(env!("CARGO_MANIFEST_DIR"), group, &["go"])
        {
            lumink_test_support::textmate::compare_input(&input, &mut Go);
        }
    }
}

#[test]
fn preserves_crlf_coordinates_and_final_empty_line() {
    let (source, adjusted) = lumink_test_support::textmate::with_crlf(
        include_str!("../inputs/syntax/literals.go"),
        include_str!("../snapshots/textmate/syntax/literals.go.tsv"),
    );
    check_reference(&source, &adjusted);
}

fn check_semantics(path: &Path) {
    if path.is_dir() {
        for entry in fs::read_dir(path).unwrap() {
            check_semantics(&entry.unwrap().path());
        }
        return;
    }
    if path.extension().is_none_or(|extension| extension != "go") {
        return;
    }
    let source = fs::read_to_string(path).unwrap();
    let zed = tokenize_with_syntax(&mut Go, &source, Mode::Combined, SyntaxMode::Zed)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let vscode = tokenize_with_syntax(&mut Go, &source, Mode::Combined, SyntaxMode::Vscode)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let independent = tokenize_semantic(&mut Go, &source)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    assert_eq!(
        zed.semantic_tokens(),
        vscode.semantic_tokens(),
        "{}",
        path.display()
    );
    assert_eq!(
        zed.semantic_tokens(),
        independent.semantic_tokens(),
        "{}",
        path.display()
    );
    for encoding in [PositionEncoding::Utf8, PositionEncoding::Utf16] {
        assert_eq!(
            encode_semantic_tokens(&zed, encoding),
            encode_semantic_tokens(&vscode, encoding),
            "{}",
            path.display()
        );
        assert_eq!(
            encode_semantic_tokens(&zed, encoding),
            encode_semantic_tokens(&independent, encoding),
            "{}",
            path.display()
        );
    }
}

#[test]
fn syntax_selection_preserves_raw_and_lsp_semantics_for_every_fixture() {
    check_semantics(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/inputs"));
    let parser_tests = Path::new(super::PARSER_DIR).join("tests");
    check_semantics(&parser_tests.join("inputs"));
    check_semantics(&parser_tests.join("fixtures/go/src/strings"));
}

#[test]
fn both_syntax_modes_highlight_the_source_after_a_parse_error() {
    let source = "package 示例\nfunc broken( {\nvar 结果 = 42";
    let zed = tokenize_with_syntax(&mut Go, source, Mode::Combined, SyntaxMode::Zed).unwrap();
    let vscode = tokenize_with_syntax(&mut Go, source, Mode::Combined, SyntaxMode::Vscode).unwrap();
    let semantic = tokenize_semantic(&mut Go, source).unwrap();
    assert_eq!(zed.semantic_tokens(), semantic.semantic_tokens());
    assert_eq!(vscode.semantic_tokens(), semantic.semantic_tokens());
    for (text, capture, scope) in [
        ("package", "keyword", "keyword.package.go"),
        ("broken", "variable", "variable.other.go"),
        ("结果", "variable", "variable.other.assignment.go"),
        ("42", "number", "constant.numeric.decimal.go"),
    ] {
        let start = source.find(text).unwrap() as u32;
        let range = ByteRange {
            start,
            end: start + text.len() as u32,
        };
        assert!(
            zed.captures().unwrap().iter().any(|item| {
                item.range == range && zed.metadata().capture_names[item.kind.0 as usize] == capture
            }),
            "{text}"
        );
        assert!(
            vscode
                .vscode_syntax()
                .unwrap()
                .runs()
                .any(|(span, scopes)| span == range && scopes.contains(scope)),
            "{text}"
        );
    }
}
