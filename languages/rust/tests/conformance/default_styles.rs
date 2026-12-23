//! The expected highlights were captured through Lumink's reference renderer
//! at c861a48c. They describe the visible behavior of the Zed compatibility
//! mode, including tokens that isolated rust-analyzer sessions rarely emit.

use crate::support::{self, RecordedLanguage};
use lumink_core::{
    Language, LanguageMetadata, Legend, Mode, SemanticToken, Style, Theme, TokenTypeId,
    TokenizedDocument, compose, tokenize,
};
use lumink_language_rust::Rust;
use lumink_test_support::{fixtures, palette};

// Validate every style field, including spans omitted from the snapshot.
fn highlights(document: &TokenizedDocument<'_>, theme: &Theme<'_>) -> String {
    let spans = compose(document, theme).unwrap();
    let roles = spans.into_iter().filter_map(|span| {
        let role = support::role(span.style);
        assert_eq!(span.style, support::style(role));
        (role != "base").then_some((span.range, role))
    });
    fixtures::highlight_snapshot(document.source(), roles)
}

#[test]
fn renders_semantic_highlights_for_rust_sources() {
    for input in fixtures::inputs(env!("CARGO_MANIFEST_DIR"), "", &["rs"]) {
        let name = input.name.trim_end_matches(".rs");
        let document = tokenize(&mut Rust, &input.source, Mode::SemanticOnly).unwrap();
        let rendered = highlights(&document, &support::theme());
        lumink_test_support::assert_snapshot!(format!("{name}_semantic"), rendered);
    }
}

// Supply semantic tokens directly for kinds that isolated rust-analyzer
// sessions reserve or omit when syntax highlighting already covers the text.
fn probe<'s>(
    metadata: &'static LanguageMetadata,
    source: &'s str,
    tokens: &[(&str, &str)],
) -> TokenizedDocument<'s> {
    let mut offset = 0;
    let mut semantic = Vec::with_capacity(tokens.len());
    for &(text, kind) in tokens {
        let start = offset + source[offset..].find(text).unwrap();
        offset = start + text.len();
        let index = metadata
            .legend
            .token_types
            .iter()
            .position(|&name| name == kind)
            .unwrap();
        semantic.push(SemanticToken {
            range: (start as u32..offset as u32).into(),
            kind: TokenTypeId(index as u32),
            modifiers: 0,
        });
    }
    let mut language = RecordedLanguage {
        metadata,
        captures: vec![],
        semantic,
    };
    tokenize(&mut language, source, Mode::SemanticOnly).unwrap()
}

#[test]
fn renders_extended_tokens_with_the_diagnostic_theme() {
    let source = r#"expand! {
    Vec::<u8>[0].count() & 1 == 0 || !true;
    log!("{:?}", 'a');
}"#;
    let document = probe(
        Rust.metadata(),
        source,
        &[
            ("expand", "procMacro"),
            ("!", "macroBang"),
            ("{", "brace"),
            ("Vec", "type"),
            ("::", "punctuation"),
            ("<", "angle"),
            ("u8", "builtinType"),
            (">", "angle"),
            ("[", "bracket"),
            ("0", "number"),
            ("]", "bracket"),
            (".", "dot"),
            ("count", "method"),
            ("&", "bitwise"),
            ("==", "comparison"),
            ("||", "logical"),
            ("!", "negation"),
            ("true", "boolean"),
            (";", "semicolon"),
            ("{:?}", "formatSpecifier"),
            ("'a'", "character"),
            ("}", "brace"),
        ],
    );
    let rendered = highlights(&document, &support::theme());
    lumink_test_support::assert_snapshot!("extended_semantic", rendered);
}

#[test]
fn attributes_use_the_first_available_color() {
    let source = "#[clippy::lint] #[derive(Debug)] #[helper]";
    let document = probe(
        Rust.metadata(),
        source,
        &[
            ("clippy", "toolModule"),
            ("lint", "attribute"),
            ("derive", "builtinAttribute"),
            ("Debug", "derive"),
            ("helper", "deriveHelper"),
        ],
    );
    let red = Style {
        foreground: Some([255, 0, 0, 255]),
        ..Style::default()
    };
    let blue = Style {
        foreground: Some([0, 0, 255, 255]),
        ..Style::default()
    };
    let mut theme = Theme {
        styles: [("attribute", red.into()), ("decorator", blue.into())].into(),
        ..Theme::default()
    };
    for (remove, expected) in [
        (None, red),
        (Some("attribute"), blue),
        (Some("decorator"), Style::default()),
    ] {
        if let Some(key) = remove {
            theme.styles.remove(key);
        }
        let bytes = support::byte_styles(&document, &theme);
        for token in document.semantic_tokens() {
            let start = token.range.start as usize;
            let end = token.range.end as usize;
            assert!(
                bytes[start..end].iter().all(|style| *style == expected),
                "{}",
                &source[start..end]
            );
        }
    }
}

#[test]
fn rust_preserves_the_shared_operator_color_and_specializes_labels() {
    static SHARED: LanguageMetadata = LanguageMetadata::new(
        "rust",
        &[],
        Legend {
            token_types: &["label", "operator"],
            token_modifiers: &[],
        },
        &[Mode::SemanticOnly],
    );
    let source = "'outer: loop { break 'outer unsafe { *pointer }; }";
    let tokens = &[("'outer", "label"), ("*", "operator")];
    let shared = probe(&SHARED, source, tokens);
    let rust = probe(Rust.metadata(), source, tokens);
    let mut theme = support::theme();
    let operator = source.find('*').unwrap();
    let original = support::byte_styles(&shared, &theme);
    let styled = support::byte_styles(&rust, &theme);
    assert_eq!(original[0], support::style("label"));
    assert_eq!(styled[0], support::style("lifetime"));
    assert_eq!(original[operator], support::style("operator"));
    assert_eq!(styled[operator], original[operator]);

    for key in ["lifetime", "operator"] {
        theme.styles.remove(key);
        assert_eq!(
            support::byte_styles(&rust, &theme),
            support::byte_styles(&shared, &theme)
        );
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
