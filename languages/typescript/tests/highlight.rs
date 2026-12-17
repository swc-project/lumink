use lumink_core::{
    ColorPatch, Highlighter, InvalidOutput, Language, Mode, PositionEncoding, Selector, StylePatch,
    SyntaxMode, Theme, VscodeSelector, encode_semantic_tokens, render_ansi, render_html,
    tokenize_with_syntax,
};
use lumink_language_typescript::TypeScript;

fn theme(syntax: SyntaxMode) -> Theme<'static> {
    let mut theme = Theme {
        document_style: StylePatch {
            foreground: ColorPatch::Set([200, 210, 220, 255]),
            background: ColorPatch::Set([1, 2, 3, 255]),
            ..StylePatch::default()
        },
        semantic_rules: vec![(
            Selector::parse("parameter.declaration:typescript").unwrap(),
            StylePatch {
                bold: Some(true),
                ..StylePatch::default()
            },
        )],
        ..Theme::default()
    };
    match syntax {
        SyntaxMode::Zed => {
            theme.styles = TypeScript::default()
                .metadata()
                .capture_names
                .iter()
                .enumerate()
                .map(|(i, &name)| {
                    (
                        name,
                        StylePatch {
                            foreground: ColorPatch::Set([i as u8, 100, 200, 255]),
                            ..StylePatch::default()
                        },
                    )
                })
                .collect();
        }
        SyntaxMode::Vscode => {
            theme.vscode_syntax = Some(vec![
                (
                    VscodeSelector::parse("source.ts").unwrap(),
                    StylePatch {
                        foreground: ColorPatch::Set([20, 30, 40, 255]),
                        ..StylePatch::default()
                    },
                ),
                (
                    VscodeSelector::parse("entity.name.function.ts").unwrap(),
                    StylePatch {
                        italic: Some(true),
                        ..StylePatch::default()
                    },
                ),
            ]);
        }
    }
    theme
}

#[test]
fn high_level_api_preserves_tokens_spans_rendering_and_lsp_encoding() {
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        let theme = theme(syntax);
        for (mut language, bound_language) in [
            (TypeScript::default(), TypeScript::default()),
            (
                TypeScript::without_builtins(),
                TypeScript::without_builtins(),
            ),
        ] {
            let prepared = theme.prepare(language.metadata());
            let mut highlighter =
                Highlighter::with_mode(bound_language, &theme, Mode::Combined).unwrap();
            assert!(std::ptr::eq(highlighter.metadata(), language.metadata()));
            for source in [
                "",
                "export const 名称 = (值: string) => 值;\r\n名称(\"😀\"); undefined;",
                include_str!("inputs/semantic/highlight-evidence.ts"),
                include_str!("inputs/roles/agreement.ts"),
            ] {
                let tokens =
                    tokenize_with_syntax(&mut language, source, Mode::Combined, syntax).unwrap();
                let styled = prepared.compose_document(&tokens).unwrap();
                let output = highlighter.highlight_document(source).unwrap();
                assert_eq!(output.tokens().source(), source);
                assert_eq!(output.tokens().semantic_tokens(), tokens.semantic_tokens());
                assert_eq!(output.tokens().syntax_mode(), Some(syntax));
                assert_eq!(output.tokens().captures(), tokens.captures());
                match (output.tokens().vscode_syntax(), tokens.vscode_syntax()) {
                    (Some(actual), Some(expected)) => assert!(actual.runs().eq(expected.runs())),
                    (None, None) => {}
                    _ => panic!("syntax representations differ"),
                }
                assert_eq!(output.styled().spans(), styled.spans());
                assert_eq!(
                    highlighter.highlight_html(source).unwrap(),
                    render_html(&styled)
                );
                assert_eq!(
                    highlighter.highlight_ansi(source).unwrap(),
                    render_ansi(&styled)
                );
                for encoding in [
                    PositionEncoding::Utf8,
                    PositionEncoding::Utf16,
                    PositionEncoding::Utf32,
                ] {
                    assert_eq!(
                        encode_semantic_tokens(output.tokens(), encoding).unwrap(),
                        encode_semantic_tokens(&tokens, encoding).unwrap()
                    );
                }
            }
        }
    }
}

#[test]
fn semantic_export_does_not_enable_semantic_only_typescript_coloring() {
    assert!(matches!(
        Highlighter::with_mode(TypeScript::default(), &Theme::default(), Mode::SemanticOnly),
        Err(InvalidOutput::UnsupportedMode(Mode::SemanticOnly))
    ));
}
