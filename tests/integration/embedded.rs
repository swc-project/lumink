use lumink_core::{
    ColorPatch, EmbeddedHighlighter, Highlighter, Language, Mode, Selector, StylePatch,
    StyledDocument, StyledSpan, SyntaxMode, Theme, VscodeSelector, render_ansi, render_html,
};
use lumink_language_json::{Json, Jsonc};
use lumink_language_markdown::Markdown;
use lumink_language_rust::{Rust, RustSession};
use lumink_language_typescript::{JavaScript, Jsx, Tsx, TypeScript};

fn theme(syntax: SyntaxMode) -> Theme<'static> {
    let mut theme = Theme {
        document_style: StylePatch {
            foreground: ColorPatch::Set([220, 221, 222, 255]),
            background: ColorPatch::Set([1, 2, 3, 255]),
            ..StylePatch::default()
        },
        semantic_rules: TypeScript::default()
            .metadata()
            .legend
            .token_types
            .iter()
            .enumerate()
            .map(|(index, &kind)| {
                (
                    Selector::parse(kind).unwrap(),
                    StylePatch {
                        foreground: ColorPatch::Set([240, index as u8, 244, 255]),
                        ..StylePatch::default()
                    },
                )
            })
            .collect(),
        ..Theme::default()
    };
    match syntax {
        SyntaxMode::Zed => {
            theme.styles = Markdown
                .metadata()
                .capture_names
                .iter()
                .chain(TypeScript::default().metadata().capture_names)
                .enumerate()
                .map(|(index, &name)| {
                    (
                        name,
                        StylePatch {
                            foreground: ColorPatch::Set([index as u8, 50, 90, 255]),
                            italic: Some(true),
                            ..StylePatch::default()
                        },
                    )
                })
                .collect();
        }
        SyntaxMode::Vscode => {
            theme.vscode_syntax = Some(
                [
                    "text.html.markdown",
                    "markup.fenced_code.block.markdown",
                    "source.ts",
                    "keyword",
                    "entity.name.function.ts",
                    "constant.numeric",
                ]
                .into_iter()
                .enumerate()
                .map(|(index, selector)| {
                    (
                        VscodeSelector::parse(selector).unwrap(),
                        StylePatch {
                            foreground: ColorPatch::Set([index as u8, 80, 120, 255]),
                            italic: Some(true),
                            ..StylePatch::default()
                        },
                    )
                })
                .collect(),
            );
        }
    }
    theme
}

fn clipped(document: &StyledDocument<'_>, range: std::ops::Range<usize>) -> Vec<StyledSpan> {
    document
        .spans()
        .iter()
        .filter_map(|span| {
            let start = span.range.start.max(range.start);
            let end = span.range.end.min(range.end);
            (start < end).then(|| StyledSpan {
                range: start - range.start..end - range.start,
                style: span.style,
            })
        })
        .collect()
}

#[test]
fn rust_fences_share_analysis_without_sharing_declarations() {
    let source = concat!(
        "~~~rust\r\nfn 名称() {}\r\nfn f() { 名称(); }\r\n~~~\r\n\r\n",
        "~~~rust\nfn f() { 名称(); }\n~~~\n",
    );
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        let theme = theme(syntax);
        let embedded = || {
            EmbeddedHighlighter::new(
                Highlighter::with_mode(Markdown, &theme, Mode::Combined).unwrap(),
            )
        };
        let mut isolated = embedded();
        isolated
            .register(Highlighter::with_mode(Rust, &theme, Mode::Combined).unwrap())
            .unwrap();
        let mut shared = embedded();
        shared
            .register(
                Highlighter::with_mode(RustSession::default(), &theme, Mode::Combined).unwrap(),
            )
            .unwrap();
        let expected = isolated.highlight_document(source).unwrap();
        let actual = shared.highlight_document(source).unwrap();
        assert_eq!(expected.layers().len(), 3);
        assert_eq!(actual.layers().len(), expected.layers().len());
        for (layer, reference) in actual.layers().iter().zip(expected.layers()) {
            assert_eq!(layer.range(), reference.range());
            let (a, b) = (layer.tokens(), reference.tokens());
            assert_eq!(a.semantic_tokens(), b.semantic_tokens());
            assert_eq!(a.captures(), b.captures());
            if let Some(scopes) = b.vscode_syntax() {
                assert!(a.vscode_syntax().unwrap().runs().eq(scopes.runs()));
            }
        }
        assert_eq!(render_html(actual.styled()), render_html(expected.styled()));
    }
}

#[test]
fn typescript_fences_preserve_independent_tokens_styles_and_exact_source_positions() {
    let first = "export const 名称 = (值: string) => 值;\r\n名称(\"😀\");\r\n";
    let second = "const value = 42;\nvalue;\n";
    let source = format!(
        "# 示例\r\n\r\n```typescript title=test\r\n{first}```\r\n\r\n~~~typescript\n{second}~~~\n尾部\n"
    );
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        let theme = theme(syntax);
        let mut markdown = Highlighter::with_mode(Markdown, &theme, Mode::Combined).unwrap();
        let parent = markdown.highlight_document(&source).unwrap();
        let mut highlighter = EmbeddedHighlighter::new(markdown);
        highlighter
            .register(
                Highlighter::with_mode(TypeScript::default(), &theme, Mode::Combined).unwrap(),
            )
            .unwrap();
        let output = highlighter.highlight_document(&source).unwrap();
        let (root, children) = output.layers().split_first().unwrap();
        assert_eq!(children.len(), 2);
        let root = root.tokens();
        let host = parent.tokens();
        assert_eq!(root.semantic_tokens(), host.semantic_tokens());
        assert_eq!(root.captures(), host.captures());
        if let Some(scopes) = host.vscode_syntax() {
            assert!(root.vscode_syntax().unwrap().runs().eq(scopes.runs()));
        }
        let mut typescript =
            Highlighter::with_mode(TypeScript::default(), &theme, Mode::Combined).unwrap();
        for (layer, body) in children.iter().zip([first, second]) {
            let start = source.find(body).unwrap();
            let expected = typescript.highlight_document(body).unwrap();
            assert_eq!(
                layer.range(),
                (start as u32..(start + body.len()) as u32).into()
            );
            assert_eq!(layer.tokens().source(), body);
            assert!(std::ptr::eq(
                layer.tokens().metadata(),
                expected.tokens().metadata()
            ));
            assert_eq!(
                layer.tokens().semantic_tokens(),
                expected.tokens().semantic_tokens()
            );
            assert_eq!(layer.tokens().captures(), expected.tokens().captures());
            if let Some(actual) = layer.tokens().vscode_syntax() {
                assert!(
                    actual
                        .runs()
                        .eq(expected.tokens().vscode_syntax().unwrap().runs())
                );
            }
            assert_eq!(
                clipped(output.styled(), start..start + body.len()),
                expected.styled().spans()
            );
        }
        let first_start = source.find(first).unwrap();
        assert_eq!(
            clipped(output.styled(), 0..first_start),
            clipped(parent.styled(), 0..first_start)
        );
        let second_end = source.find(second).unwrap() + second.len();
        assert_eq!(
            clipped(output.styled(), second_end..source.len()),
            clipped(parent.styled(), second_end..source.len())
        );
        let reconstructed: String = output
            .styled()
            .spans()
            .iter()
            .map(|span| &source[span.range.clone()])
            .collect();
        assert_eq!(reconstructed, source);
        assert!(render_html(output.styled()).contains("&#13;"));
        assert!(render_ansi(output.styled()).contains("\x1b["));
    }
}

#[test]
fn unknown_missing_and_empty_fences_keep_the_original_markdown_styles() {
    let source = "```unknown\nconst value = 1;\n```\n\n```\nplain\n```\n\n```typescript\n```\n";
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        let theme = theme(syntax);
        let mut root = Highlighter::with_mode(Markdown, &theme, Mode::Combined).unwrap();
        let expected = root.highlight_document(source).unwrap();
        let mut highlighter = EmbeddedHighlighter::new(root);
        highlighter
            .register(
                Highlighter::with_mode(TypeScript::default(), &theme, Mode::Combined).unwrap(),
            )
            .unwrap();
        let output = highlighter.highlight_document(source).unwrap();
        assert_eq!(output.layers().len(), 1);
        assert_eq!(output.styled().spans(), expected.styled().spans());
    }
}

#[test]
fn transformed_quote_list_and_indentation_bodies_keep_markdown_highlighting() {
    for source in [
        "> ```typescript\n> const first = 1;\n> first;\n> ```\n",
        "- item\n  ```typescript\n  const first = 1;\n  first;\n  ```\n",
        "  ```typescript\n  const first = 1;\n  first;\n  ```\n",
        " ```typescript\n\tconst first = 1;\n\tfirst;\n ```\n",
    ] {
        let theme = theme(SyntaxMode::Zed);
        let mut root = Highlighter::with_mode(Markdown, &theme, Mode::Combined).unwrap();
        let expected = root.highlight_document(source).unwrap();
        let mut highlighter = EmbeddedHighlighter::new(root);
        highlighter
            .register(
                Highlighter::with_mode(TypeScript::default(), &theme, Mode::Combined).unwrap(),
            )
            .unwrap();
        let output = highlighter.highlight_document(source).unwrap();
        assert_eq!(output.layers().len(), 1, "{source:?}");
        assert_eq!(output.styled().spans(), expected.styled().spans());
    }
}

#[test]
fn unclosed_fence_ends_at_the_document_boundary() {
    let theme = theme(SyntaxMode::Zed);
    let mut highlighter =
        EmbeddedHighlighter::new(Highlighter::with_mode(Markdown, &theme, Mode::Combined).unwrap());
    highlighter
        .register(Highlighter::with_mode(TypeScript::default(), &theme, Mode::Combined).unwrap())
        .unwrap();
    let first = highlighter
        .highlight_document("```typescript\nconst value = 1;")
        .unwrap();
    let next = highlighter.highlight_document("# Next").unwrap();
    drop(highlighter);
    assert_eq!(first.layers()[1].tokens().source(), "const value = 1;");
    assert_eq!(next.layers().len(), 1);
    assert_eq!(next.layers()[0].tokens().source(), "# Next");
}

#[test]
fn markdown_and_child_coloring_modes_are_independent() {
    let theme = theme(SyntaxMode::Zed);
    let mut highlighter = EmbeddedHighlighter::new(
        Highlighter::with_mode(Markdown, &theme, Mode::SemanticOnly).unwrap(),
    );
    highlighter
        .register(Highlighter::with_mode(TypeScript::default(), &theme, Mode::Combined).unwrap())
        .unwrap();
    let output = highlighter
        .highlight_document("```typescript\nconst value = 1;\n```\n")
        .unwrap();
    assert_eq!(output.layers()[0].tokens().mode(), Mode::SemanticOnly);
    assert_eq!(output.layers()[1].tokens().mode(), Mode::Combined);
}

#[test]
fn a_single_logical_line_inside_a_quote_can_still_be_borrowed_directly() {
    let source = "> ```typescript\n> const value = 1;\n> ```\n";
    let theme = theme(SyntaxMode::Zed);
    let mut highlighter =
        EmbeddedHighlighter::new(Highlighter::with_mode(Markdown, &theme, Mode::Combined).unwrap());
    highlighter
        .register(Highlighter::with_mode(TypeScript::default(), &theme, Mode::Combined).unwrap())
        .unwrap();
    let output = highlighter.highlight_document(source).unwrap();
    assert_eq!(output.layers().len(), 2);
    assert_eq!(output.layers()[1].tokens().source(), "const value = 1;\n");
    let start = output.layers()[1].range().start as usize;
    assert_eq!(&source[start - 2..start], "> ");
}

#[test]
fn fenced_regions_in_containers_keep_their_language_and_source_order() {
    let source = concat!(
        "- ```go\n  package p\n  ```\n\n",
        "> [!NOTE]\n> ```lua\n> return 1\n> ```\n\n",
        "[^note]: ```python\n    pass\n    ```\n\n",
        "Term\n: ```json\n  {}\n  ```\n",
    );
    let output = Markdown
        .collect_embedded_tokens(source, Mode::SemanticOnly, SyntaxMode::Zed)
        .unwrap()
        .unwrap();
    let regions: Vec<_> = output
        .embedded
        .iter()
        .map(|region| {
            let body = &source[region.range.start as usize..region.range.end as usize];
            (region.language_id, body)
        })
        .collect();
    assert_eq!(
        regions,
        [
            ("go", "package p\n"),
            ("lua", "return 1\n"),
            ("python", "pass\n"),
            ("json", "{}\n")
        ]
    );
}

#[test]
fn nested_markdown_fences_use_child_ownership_and_accumulated_root_offsets() {
    let body = "const value = 1;\n";
    let source = format!("````markdown\n# Inner\n\n```typescript\n{body}```\n````\n");
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        let theme = theme(syntax);
        let mut highlighter = EmbeddedHighlighter::new(
            Highlighter::with_mode(Markdown, &theme, Mode::Combined).unwrap(),
        );
        highlighter
            .register(
                Highlighter::with_mode(TypeScript::default(), &theme, Mode::Combined).unwrap(),
            )
            .unwrap();
        let output = highlighter.highlight_document(&source).unwrap();
        assert_eq!(output.layers().len(), 3);
        let start = source.find(body).unwrap();
        assert_eq!(
            output.layers()[2].range(),
            (start as u32..(start + body.len()) as u32).into()
        );
        let expected = Highlighter::with_mode(TypeScript::default(), &theme, Mode::Combined)
            .unwrap()
            .highlight_document(body)
            .unwrap();
        assert_eq!(
            clipped(output.styled(), start..start + body.len()),
            expected.styled().spans()
        );
        let heading = source.find("# Inner").unwrap();
        let inner = output.layers()[1].tokens().source();
        let local_heading = inner.find("# Inner").unwrap();
        let expected = Highlighter::with_mode(Markdown, &theme, Mode::Combined)
            .unwrap()
            .highlight_document(inner)
            .unwrap();
        assert_eq!(
            clipped(output.styled(), heading..heading + 7),
            clipped(expected.styled(), local_heading..local_heading + 7)
        );
    }
}

fn embedded<L: Language>(language: L, id: &str)
where
    L::Error: std::error::Error + 'static,
{
    let theme = Theme::default();
    let root = Highlighter::with_mode(Markdown, &theme, Mode::Combined).unwrap();
    let mut highlighter = EmbeddedHighlighter::new(root);
    highlighter
        .register(Highlighter::with_mode(language, &theme, Mode::Combined).unwrap())
        .unwrap();
    let body = match id {
        "json" => "{\"key\": \"😀\"}\r\n",
        "jsonc" => "// key\r\n{\"key\": \"😀\",}\r\n",
        _ => "(function work() { return '😀'; })\r\n",
    };
    let source = format!("# Host\r\n\r\n```{id}\r\n{body}```\r\n");
    let document = highlighter.highlight_document(&source).unwrap();
    assert_eq!(document.layers().len(), 2, "{id}");
    let child = &document.layers()[1];
    assert_eq!(child.tokens().metadata().language, id);
    assert_eq!(child.tokens().source(), body);
    let range = child.range();
    assert_eq!(&source[range.start as usize..range.end as usize], body);
}

#[test]
fn every_entry_registers_individually_for_its_markdown_fence_id() {
    embedded(TypeScript::default(), "typescript");
    embedded(Tsx::default(), "typescriptreact");
    embedded(JavaScript::default(), "javascript");
    embedded(Jsx::default(), "javascriptreact");
    embedded(Json, "json");
    embedded(Jsonc, "jsonc");
}

#[test]
fn syntax_only_php_registers_individually_for_markdown_fences() {
    use lumink_core::{EmbeddedHighlighter, Highlighter, Mode, Theme};
    use lumink_language_php::Php;
    let body = "<?php echo '😀'; ?>\r\n";
    for theme in [
        Theme::default(),
        Theme {
            vscode_syntax: Some(Vec::new()),
            ..Theme::default()
        },
    ] {
        let mut php = Highlighter::with_mode(Php, &theme, Mode::Combined).unwrap();
        let standalone = php.highlight_document(body).unwrap();
        let root =
            Highlighter::with_mode(lumink_language_markdown::Markdown, &theme, Mode::Combined)
                .unwrap();
        let mut embedded = EmbeddedHighlighter::new(root);
        embedded.register(php).unwrap();
        let source = format!("```php\r\n{body}```\r\n");
        let document = embedded.highlight_document(&source).unwrap();
        let child = &document.layers()[1];
        assert_eq!(child.tokens().source(), body);
        assert_eq!(child.tokens().metadata().language, "php");
        assert_eq!(child.tokens().captures(), standalone.tokens().captures());
        assert_eq!(
            child
                .tokens()
                .vscode_syntax()
                .map(|syntax| syntax.runs().collect::<Vec<_>>()),
            standalone
                .tokens()
                .vscode_syntax()
                .map(|syntax| syntax.runs().collect::<Vec<_>>())
        );
        assert!(child.tokens().semantic_tokens().is_empty());
    }
}

#[test]
fn graphql_registers_individually_for_markdown_in_both_syntax_modes() {
    use lumink_core::{EmbeddedHighlighter, Highlighter, Mode, Theme};
    use lumink_language_graphql::Graphql;
    for theme in [
        Theme::default(),
        Theme {
            vscode_syntax: Some(Vec::new()),
            ..Theme::default()
        },
    ] {
        let root =
            Highlighter::with_mode(lumink_language_markdown::Markdown, &theme, Mode::Combined)
                .unwrap();
        let graphql = Highlighter::with_mode(Graphql, &theme, Mode::Combined).unwrap();
        let mut highlighter = EmbeddedHighlighter::new(root);
        highlighter.register(graphql).unwrap();
        let document = highlighter
            .highlight_document("```graphql\r\nquery Q { name }\r\n```\r\n")
            .unwrap();
        assert_eq!(document.layers().len(), 2);
        assert_eq!(document.layers()[1].tokens().metadata().language, "graphql");
        assert_eq!(
            document.layers()[1].tokens().source(),
            "query Q { name }\r\n"
        );
    }
}
