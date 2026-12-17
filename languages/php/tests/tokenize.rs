use lumink_core::{
    Highlighter, Language, Mode, PositionEncoding, SyntaxMode, Theme, encode_semantic_tokens,
    tokenize, tokenize_semantic, tokenize_with_syntax,
};
use lumink_language_php::{Php, PhpError};

#[test]
fn syntax_only_php_has_an_explicit_empty_semantic_contract() {
    let source = "<?php function greet(string $name): string { return $name; }";
    let document = tokenize(&mut Php, source, Mode::Combined).unwrap();
    assert_eq!(document.metadata().language, "php");
    assert_eq!(
        document.metadata().modes,
        &[Mode::SyntaxOnly, Mode::Combined]
    );
    assert!(document.metadata().legend.token_types.is_empty());
    assert!(document.metadata().legend.token_modifiers.is_empty());
    assert!(!document.captures().unwrap().is_empty());
    assert!(document.semantic_tokens().is_empty());
    let semantic = tokenize_semantic(&mut Php, source).unwrap();
    assert_eq!(semantic.mode(), Mode::SemanticOnly);
    assert!(semantic.captures().is_none());
    for encoding in [
        PositionEncoding::Utf8,
        PositionEncoding::Utf16,
        PositionEncoding::Utf32,
    ] {
        assert!(
            encode_semantic_tokens(&document, encoding)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            encode_semantic_tokens(&document, encoding),
            encode_semantic_tokens(&semantic, encoding)
        );
    }
    assert_eq!(
        Php.collect_tokens(source, Mode::SemanticOnly).unwrap_err(),
        PhpError::UnsupportedMode
    );
    let vscode =
        tokenize_with_syntax(&mut Php, source, Mode::Combined, SyntaxMode::Vscode).unwrap();
    assert!(vscode.vscode_syntax().is_some());
    assert!(vscode.semantic_tokens().is_empty());
}

#[test]
fn recovery_keeps_every_unicode_and_crlf_prefix_in_original_coordinates() {
    for source in [
        "<?php $名称 = \"café😀\";\r\nfunction work(?Thing $item): int { return 42; }\r\n",
        "<a title=\"<?= $名称 ?> 😀\"><?php echo \"{$名称}\"; ?></a>\r\n",
        "<?php $html = <<<HTML\r\n<section title=\"😀\">{$name}</section>\r\nHTML;\r\n",
        "<?php /* unfinished 😀",
    ] {
        for end in source.char_indices().map(|(i, _)| i).chain([source.len()]) {
            let input = &source[..end];
            let document = tokenize(&mut Php, input, Mode::Combined).unwrap();
            assert_eq!(document.source(), input);
            for capture in document.captures().unwrap() {
                assert!(!capture.range.is_empty());
                assert!(
                    input
                        .get(capture.range.start as usize..capture.range.end as usize)
                        .is_some()
                );
            }
            let vscode = tokenize_with_syntax(&mut Php, input, Mode::Combined, SyntaxMode::Vscode)
                .unwrap_or_else(|error| panic!("prefix {input:?}: {error}"));
            assert!(vscode.semantic_tokens().is_empty());
            assert_eq!(vscode.source(), input);
        }
    }
}

#[test]
fn single_language_api_renders_without_semantic_analysis() {
    let theme = Theme::default();
    let body = "<?php echo '😀'; ?>\r\n";
    let mut language = Highlighter::with_mode(Php, &theme, Mode::Combined).unwrap();
    let standalone = language.highlight_document(body).unwrap();
    assert_eq!(standalone.tokens().source(), body);
    assert!(lumink_core::render_html(standalone.styled()).contains("😀"));
    assert!(lumink_core::render_ansi(standalone.styled()).contains("😀"));
}

#[test]
fn template_text_is_not_parsed_or_colored_as_html() {
    let source = "<main><?php echo '😀'; ?></main>";
    let theme = lumink_core::Theme {
        document_style: lumink_core::Style {
            foreground: Some([1, 2, 3, 255]),
            ..lumink_core::Style::default()
        }
        .into(),
        styles: [(
            "tag",
            lumink_core::Style {
                foreground: Some([9, 8, 7, 255]),
                ..lumink_core::Style::default()
            },
        )]
        .into_iter()
        .map(|(name, style)| (name, style.into()))
        .collect(),
        ..lumink_core::Theme::default()
    };
    let document = tokenize(&mut Php, source, Mode::Combined).unwrap();
    let spans = lumink_core::compose(&document, &theme).unwrap();
    assert_eq!(spans.first().unwrap().style, theme.base_style());
    assert_eq!(spans.last().unwrap().style, theme.base_style());
}
