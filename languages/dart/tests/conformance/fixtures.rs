use lumink_core::{Language, Mode, SyntaxMode, tokenize_with_syntax};
use lumink_language_dart::{Dart, parser::span_text};

use super::support::check_projections;

const MODERN: &str = include_str!("../inputs/modern.dart");

#[test]
fn projections_share_semantics_and_keep_disjoint_utf8_spans() {
    for source in [
        MODERN,
        include_str!("../inputs/ambiguity.dart"),
        include_str!("../inputs/incomplete.dart"),
        include_str!("../inputs/missing-close.dart"),
        "\u{feff}/* 🌱 */\r\nvoid f() { print('λ'); }\r\n",
        "",
    ] {
        check_projections(source);
    }
}

#[test]
fn sdk_fixtures_support_both_projections_and_semantic_modes() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../parsers/dart/tests/fixtures/dart");
    let manifest = std::fs::read_to_string(root.join("manifest.tsv")).unwrap();
    for row in manifest.lines().skip(1) {
        let (path, _) = row.split_once('\t').unwrap();
        eprintln!("checking {path}");
        let source = std::fs::read_to_string(root.join(path)).unwrap();
        check_projections(&source);
    }
}

#[test]
fn zed_and_vscode_use_structural_roles() {
    let source = "class Box { void draw(int x) { canvas?..paint(color: x); } }";
    let zed = tokenize_with_syntax(&mut Dart, source, Mode::SyntaxOnly, SyntaxMode::Zed).unwrap();
    let vscode =
        tokenize_with_syntax(&mut Dart, source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap();
    for (text, capture, scope) in [
        ("Box", "type", "entity.name.type.dart"),
        (
            "draw",
            "function.method",
            "entity.name.function.method.dart",
        ),
        ("?..", "operator", "keyword.operator.dart"),
        ("color", "label", "entity.name.label.dart"),
    ] {
        let c = zed
            .captures()
            .unwrap()
            .iter()
            .find(|c| span_text(source, c.range) == text)
            .unwrap();
        assert_eq!(Dart.metadata().capture_names[c.kind.0 as usize], capture);
        assert!(
            vscode
                .vscode_syntax()
                .unwrap()
                .runs()
                .any(|(r, s)| r == c.range && s.leaf() == Some(scope))
        );
    }
}

#[test]
fn every_edit_prefix_is_safe_in_both_syntax_modes() {
    for (i, _) in MODERN.char_indices() {
        for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
            tokenize_with_syntax(&mut Dart, &MODERN[..i], Mode::Combined, syntax).unwrap();
        }
    }
}
