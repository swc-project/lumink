use lumink_core::{Language, Mode, Style, StylePatch, SyntaxMode, Theme, compose, tokenize};
use lumink_language_rust::Rust;

use lumink_test_support::palette;

#[test]
fn registers_the_exact_pinned_zed_rust_extension_defaults() {
    let reference: serde_json::Value = serde_json::from_str(include_str!(
        "../inputs/themes/rust_semantic_token_rules.json"
    ))
    .unwrap();
    let rules = reference.as_array().unwrap();
    let defaults: Vec<_> = Rust
        .metadata()
        .semantic_fallbacks
        .iter()
        .filter(|rule| rule.syntax == SyntaxMode::Zed)
        .collect();
    assert_eq!(defaults.len(), rules.len());
    for (actual, expected) in defaults.into_iter().zip(rules) {
        assert_eq!(actual.kind, expected["token_type"].as_str());
        assert!(actual.modifiers.is_empty());
        assert_eq!(
            actual.styles,
            expected["style"]
                .as_array()
                .unwrap()
                .iter()
                .map(|name| name.as_str().unwrap())
                .collect::<Vec<_>>()
        );
        assert_eq!(actual.style, StylePatch::default());
    }
}

#[test]
fn uses_the_named_rust_default_in_both_modes_and_keeps_missing_styles_sparse() {
    let source = "fn f(value: u8) {}";
    let primitive = source.find("u8").unwrap();
    let mut theme = Theme {
        document_style: palette::style("base").into(),
        styles: [
            ("type", palette::style("type")),
            ("type.builtin", palette::style("type.builtin")),
        ]
        .into_iter()
        .map(|(name, style)| (name, style.into()))
        .collect(),
        ..Theme::default()
    };
    for mode in [Mode::Combined, Mode::SemanticOnly] {
        let document = tokenize(&mut Rust, source, mode).unwrap();
        let at_primitive = |theme: &Theme<'_>| {
            compose(&document, theme)
                .unwrap()
                .into_iter()
                .find(|span| span.range.contains(&primitive))
                .unwrap()
                .style
        };
        assert_eq!(at_primitive(&theme), palette::style("type"));
        theme.styles.remove("type");
        assert_eq!(
            at_primitive(&theme),
            if mode == Mode::Combined {
                palette::style("type.builtin")
            } else {
                palette::style("base")
            }
        );
        theme.styles.insert("type", palette::style("type").into());
    }
}

#[test]
fn never_invents_an_underline_for_mutable_tokens() {
    let source = "fn f(mut value: i32) { value += 1; }";
    let theme = Theme {
        document_style: Style::default().into(),
        ..Theme::default()
    };
    for mode in [Mode::Combined, Mode::SemanticOnly] {
        let document = tokenize(&mut Rust, source, mode).unwrap();
        assert!(
            compose(&document, &theme)
                .unwrap()
                .iter()
                .all(|span| span.style.underline.is_none())
        );
    }
}
