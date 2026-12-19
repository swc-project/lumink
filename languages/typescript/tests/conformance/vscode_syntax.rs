use std::{fs, path::Path};

use lumink_core::{
    Mode, PositionEncoding, SyntaxMode, encode_semantic_tokens, tokenize_semantic,
    tokenize_with_syntax,
};
use lumink_language_typescript::TypeScript;

fn check_reference(name: &str, source: &str, reference: &str) {
    let document = tokenize_with_syntax(
        &mut TypeScript::default(),
        source,
        Mode::Combined,
        SyntaxMode::Vscode,
    )
    .unwrap();
    lumink_test_support::textmate::assert_scopes(name, &document, reference);
}

#[test]
fn complete_textmate_stacks_for_each_input() {
    for group in ["syntax"] {
        for input in
            lumink_test_support::fixtures::inputs(env!("CARGO_MANIFEST_DIR"), group, &["ts"])
        {
            lumink_test_support::textmate::compare_input(&input, &mut TypeScript::default());
        }
    }
}

#[test]
fn this_parameter_annotation_is_nested_inside_the_parameter_list() {
    let source = "function settle(this: ReqWrap) {}";
    let document = tokenize_with_syntax(
        &mut TypeScript::default(),
        source,
        Mode::SyntaxOnly,
        SyntaxMode::Vscode,
    )
    .unwrap();
    let annotation = source.find(':').unwrap() as u32..source.find(')').unwrap() as u32;
    let mut runs = document
        .vscode_syntax()
        .unwrap()
        .runs()
        .filter(|(range, _)| annotation.contains(&range.start));
    for (text, leaf) in [
        (":", Some("keyword.operator.type.annotation.ts")),
        (" ", None),
        ("ReqWrap", Some("entity.name.type.ts")),
    ] {
        let (range, stack) = runs.next().unwrap();
        assert_eq!(&source[range.start as usize..range.end as usize], text);
        let mut expected = vec![
            "source.ts",
            "meta.function.ts",
            "meta.parameters.ts",
            "meta.type.annotation.ts",
        ];
        expected.extend(leaf);
        assert_eq!(stack, expected.as_slice());
    }
    assert!(runs.next().is_none());
}

#[test]
fn preserves_byte_coordinates_with_crlf_and_a_final_empty_line() {
    let (source, adjusted) = lumink_test_support::textmate::with_crlf(
        include_str!("../inputs/syntax/comments-unicode.ts"),
        include_str!("../snapshots/textmate/syntax/comments-unicode.ts.tsv"),
    );
    check_reference("comments-unicode CRLF", &source, &adjusted);
}

fn check_semantics(path: &Path) {
    if path.is_dir() {
        for entry in fs::read_dir(path).unwrap() {
            check_semantics(&entry.unwrap().path());
        }
        return;
    }
    if path.extension().is_none_or(|extension| extension != "ts") {
        return;
    }
    let source = fs::read_to_string(path).unwrap();
    for mut language in [TypeScript::default(), TypeScript::without_builtins()] {
        let zed =
            tokenize_with_syntax(&mut language, &source, Mode::Combined, SyntaxMode::Zed).unwrap();
        let vscode =
            tokenize_with_syntax(&mut language, &source, Mode::Combined, SyntaxMode::Vscode)
                .unwrap();
        let semantic = tokenize_semantic(&mut language, &source).unwrap();
        assert_eq!(
            zed.semantic_tokens(),
            vscode.semantic_tokens(),
            "{}",
            path.display()
        );
        assert_eq!(
            zed.semantic_tokens(),
            semantic.semantic_tokens(),
            "{}",
            path.display()
        );
        assert!(semantic.syntax_mode().is_none());
        for encoding in [
            PositionEncoding::Utf8,
            PositionEncoding::Utf16,
            PositionEncoding::Utf32,
        ] {
            assert_eq!(
                encode_semantic_tokens(&zed, encoding),
                encode_semantic_tokens(&vscode, encoding),
                "{}",
                path.display()
            );
            assert_eq!(
                encode_semantic_tokens(&zed, encoding),
                encode_semantic_tokens(&semantic, encoding),
                "{}",
                path.display()
            );
        }
    }
}

#[test]
fn syntax_selection_preserves_raw_and_lsp_semantic_output_for_all_fixtures() {
    check_semantics(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/inputs"));
}

#[test]
fn decorators_before_export_and_nested_templates_preserve_scope_order() {
    let source = r#"@dec
export class C {
    f<T>(this: C, xs: T[]) {
        return `\n${xs[key()]} \t${`inner ${xs[0]}`}`;
    }
}"#;
    let document = tokenize_with_syntax(
        &mut TypeScript::default(),
        source,
        Mode::SyntaxOnly,
        SyntaxMode::Vscode,
    )
    .unwrap();
    let scopes_at = |text: &str| {
        let offset = source.find(text).unwrap() as u32;
        document
            .vscode_syntax()
            .unwrap()
            .runs()
            .find_map(|(range, scopes)| range.contains(&offset).then_some(scopes))
            .unwrap()
    };
    assert_eq!(
        scopes_at("@").to_vec(),
        ["source.ts", "meta.decorator.ts", "punctuation.decorator.ts"]
    );
    assert!(scopes_at("export").contains("meta.class.ts"));
    assert!(scopes_at("key").contains("meta.element.access.ts"));
    assert!(scopes_at(r"\t").contains("constant.character.escape.ts"));
    assert_eq!(
        scopes_at("inner")
            .iter_rev()
            .filter(|&s| s == "string.template.ts")
            .count(),
        2
    );
}
