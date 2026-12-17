use crate::support::assert_lsp as lsp;

use std::fmt::Debug;

use lumink_core::{
    Highlighter, Language, Mode, PositionEncoding, SyntaxMode, Theme, encode_semantic_tokens,
    tokenize_semantic, tokenize_with_syntax,
};
use lumink_language_typescript::{JavaScript, Json, Jsonc, Jsx, Tsx, TypeScript};
use lumink_theme_compiler::ThemeSource;

fn contract<L: Language>(mut language: L, id: &str, source: &str)
where
    L::Error: Debug,
{
    assert_eq!(language.metadata().language, id);
    let semantic = tokenize_semantic(&mut language, source).unwrap();
    assert_eq!(semantic.mode(), Mode::SemanticOnly);
    assert!(semantic.syntax_mode().is_none());
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        let combined = tokenize_with_syntax(&mut language, source, Mode::Combined, syntax).unwrap();
        assert!(std::ptr::eq(combined.metadata(), semantic.metadata()));
        assert_eq!(
            combined.semantic_tokens(),
            semantic.semantic_tokens(),
            "{id}: {syntax:?}"
        );
        for encoding in [
            PositionEncoding::Utf8,
            PositionEncoding::Utf16,
            PositionEncoding::Utf32,
        ] {
            assert_eq!(
                encode_semantic_tokens(&combined, encoding),
                encode_semantic_tokens(&semantic, encoding)
            );
        }
    }
}

fn scopes<L: Language>(mut language: L, source: &str, expected: &str)
where
    L::Error: Debug,
{
    let document =
        tokenize_with_syntax(&mut language, source, Mode::Combined, SyntaxMode::Vscode).unwrap();
    lumink_test_support::textmate::assert_scopes(document.metadata().language, &document, expected);
}

#[test]
fn every_variant_checks_its_public_entry_point_and_both_references() {
    use lumink_test_support::fixtures::{self, Input};
    fn check<L: Language>(input: &Input, language: L, semantic: L, id: &str)
    where
        L::Error: Debug,
    {
        contract(language, id, &input.source);
        lsp(semantic, &input.source, &input.read("tsgo", "json"));
    }
    for input in fixtures::inputs(
        env!("CARGO_MANIFEST_DIR"),
        "variants",
        &["js", "jsx", "ts", "tsx", "json", "jsonc"],
    ) {
        macro_rules! entry {
            ($adapter:ty, $id:literal) => {{
                check(
                    &input,
                    <$adapter>::default(),
                    <$adapter>::without_builtins(),
                    $id,
                );
                lumink_test_support::textmate::compare_input(&input, &mut <$adapter>::default());
            }};
        }
        match std::path::Path::new(&input.name)
            .extension()
            .unwrap()
            .to_str()
            .unwrap()
        {
            "js" => entry!(JavaScript, "javascript"),
            "jsx" => entry!(Jsx, "javascriptreact"),
            "ts" => entry!(TypeScript, "typescript"),
            "tsx" => entry!(Tsx, "typescriptreact"),
            "json" => entry!(Json, "json"),
            "jsonc" => entry!(Jsonc, "jsonc"),
            _ => unreachable!(),
        }
    }
}

#[test]
fn jsx_fragments_qualified_names_spreads_and_attribute_entities_match_both_grammars() {
    let source = include_str!("../inputs/variants/jsx-structure.jsx");
    contract(Jsx::default(), "javascriptreact", source);
    contract(Tsx::default(), "typescriptreact", source);
    scopes(
        Jsx::default(),
        source,
        include_str!("../snapshots/textmate/variants/jsx-structure.jsx.tsv"),
    );
    scopes(
        Tsx::default(),
        source,
        include_str!("../snapshots/textmate/variants/jsx-structure.tsx.tsv"),
    );
}

fn theme_identity<L: Language>(language: L, id: &str, color: [u8; 4])
where
    L::Error: Debug,
{
    assert_eq!(language.metadata().language, id);
    let definition = r##"{
        "name":"language identities",
        "document":{"foreground":"#010101"},
        "syntax":{},
        "semantic":{
            "function.declaration:typescript":"#110000",
            "function.declaration:typescriptreact":"#220000",
            "function.declaration:javascript":"#330000",
            "function.declaration:javascriptreact":"#440000",
            "function.declaration:json":"#550000",
            "function.declaration:jsonc":"#660000"
        }
    }"##;
    let bytes = ThemeSource::from_json(definition.as_bytes())
        .unwrap()
        .compile()
        .unwrap();
    let theme = Theme::from_bytes(&bytes).unwrap();
    let mut highlighter = Highlighter::with_mode(language, &theme, Mode::Combined).unwrap();
    let source = "(function work() {})";
    let output = highlighter.highlight_document(source).unwrap();
    let position = source.find("work").unwrap();
    let span = output
        .styled()
        .spans()
        .iter()
        .find(|span| span.range.contains(&position))
        .unwrap();
    assert_eq!(span.style.foreground, Some(color), "{id}");
}

#[test]
fn every_entry_binds_its_own_language_qualified_semantic_styles() {
    theme_identity(TypeScript::default(), "typescript", [0x11, 0, 0, 255]);
    theme_identity(Tsx::default(), "typescriptreact", [0x22, 0, 0, 255]);
    theme_identity(JavaScript::default(), "javascript", [0x33, 0, 0, 255]);
    theme_identity(Jsx::default(), "javascriptreact", [0x44, 0, 0, 255]);
    theme_identity(Json::default(), "json", [0x55, 0, 0, 255]);
    theme_identity(Jsonc::default(), "jsonc", [0x66, 0, 0, 255]);
}

#[test]
fn json_and_jsx_prefix_recovery_preserve_original_utf8_and_crlf_coordinates() {
    let json = include_str!("../inputs/variants/sample.jsonc").replace('\n', "\r\n");
    for end in json.char_indices().map(|(n, _)| n).chain([json.len()]) {
        contract(Json::default(), "json", &json[..end]);
        contract(Jsonc::default(), "jsonc", &json[..end]);
    }
    let jsx = include_str!("../inputs/variants/sample.jsx").replace('\n', "\r\n");
    for end in jsx.char_indices().map(|(n, _)| n).chain([jsx.len()]) {
        contract(Jsx::default(), "javascriptreact", &jsx[..end]);
        contract(Tsx::default(), "typescriptreact", &jsx[..end]);
    }
}

#[test]
fn complete_semantic_streams_match_the_actual_native_typescript_go_lsp() {
    lsp(
        Jsx::without_builtins(),
        include_str!("../inputs/variants/jsx-structure.jsx"),
        include_str!("../snapshots/tsgo/variants/jsx-structure.jsx.json"),
    );
    let nested = include_str!("../inputs/variants/jsx-semantic.jsx");
    let reference = include_str!("../snapshots/tsgo/variants/jsx-semantic.jsx.json");
    lsp(Jsx::without_builtins(), nested, reference);
}

#[test]
fn json_key_capture_is_needed_when_the_actual_semantic_stream_is_empty() {
    let source = "{\"key\":\"value\"}";
    let bytes = ThemeSource::from_json(
        br##"{
        "name":"distinct JSON roles",
        "document":{},
        "syntax":{"string":"#001100","property":"#110000","property.json_key":"#220000"}
    }"##,
    )
    .unwrap()
    .compile()
    .unwrap();
    let theme = Theme::from_bytes(&bytes).unwrap();
    let mut highlighter = Highlighter::with_mode(Json::default(), &theme, Mode::Combined).unwrap();
    let document = highlighter.highlight_document(source).unwrap();
    assert!(document.tokens().semantic_tokens().is_empty());
    for (position, color) in [(2, [0x22, 0, 0, 255]), (8, [0, 0x11, 0, 255])] {
        let span = document
            .styled()
            .spans()
            .iter()
            .find(|span| span.range.contains(&position))
            .unwrap();
        assert_eq!(span.style.foreground, Some(color));
    }
}

#[test]
fn jsx_captures_style_markup_that_the_server_leaves_to_syntax() {
    let source = "const view = <Panel title=\"ok\">text &amp; {missing}</Panel>;";
    let bytes = ThemeSource::from_json(
        br##"{
        "name":"distinct JSX roles",
        "document":{"foreground":"#010101"},
        "syntax":{
            "tag.component.jsx":"#110000",
            "attribute.jsx":"#220000",
            "text.jsx":"#330000",
            "string.special":"#440000",
            "variable":"#550000"
        }
    }"##,
    )
    .unwrap()
    .compile()
    .unwrap();
    let theme = Theme::from_bytes(&bytes).unwrap();
    let mut highlighter = Highlighter::with_mode(Jsx::default(), &theme, Mode::Combined).unwrap();
    let document = highlighter.highlight_document(source).unwrap();
    for (text, color) in [
        ("Panel", 0x11),
        ("title", 0x22),
        ("text", 0x33),
        ("&amp;", 0x44),
        ("missing", 0x55),
    ] {
        let position = source.find(text).unwrap();
        let span = document
            .styled()
            .spans()
            .iter()
            .find(|span| span.range.contains(&position))
            .unwrap();
        assert_eq!(span.style.foreground, Some([color, 0, 0, 255]), "{text}");
    }
}
