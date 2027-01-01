//! Exercise the public language paths with individual features and defaults.

#[cfg(all(feature = "go", feature = "bash", feature = "css", feature = "sql"))]
#[test]
fn dedicated_and_shared_frontends_accept_the_same_caller() {
    use lumink::{
        Highlighter, Language, Mode, SyntaxMode, Theme, bash::Bash, css::Css, go::Go, sql::Sql,
    };

    fn check<L: Language + Default>(language: L, id: &str, source: &str)
    where
        L::Error: std::fmt::Debug,
    {
        for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
            let theme = Theme {
                vscode_syntax: (syntax == SyntaxMode::Vscode).then(Vec::new),
                ..Theme::default()
            };
            let mut highlighter: Highlighter<L> =
                Highlighter::with_mode(L::default(), &theme, Mode::Combined).unwrap();
            let document = highlighter.highlight_document(source).unwrap();
            assert_eq!(document.tokens().metadata().language, id);
            assert_eq!(document.tokens().syntax_mode(), Some(syntax));
            assert_eq!(document.tokens().source(), source);
        }
        assert_eq!(language.metadata().language, id);
    }

    check(Go, "go", "package main");
    check(Bash, "bash", "echo $HOME");
    check(Css, "css", "a { color: red; }");
    check(Sql, "sql", "SELECT 1");
}

#[cfg(all(feature = "ini", feature = "dotenv", feature = "markdown"))]
#[test]
fn languages_sharing_a_scanner_register_independently() {
    use lumink::{
        EmbeddedHighlighter, Highlighter, Mode, SyntaxMode, Theme, dotenv::Dotenv, ini::Ini,
        markdown::Markdown,
    };

    let source = "~~~ini\r\n[web]\r\n~~~\r\n~~~dotenv\r\nHOST=${NAME}\r\n~~~\r\n";
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        let theme = Theme {
            vscode_syntax: (syntax == SyntaxMode::Vscode).then(Vec::new),
            ..Theme::default()
        };
        let mut highlighter = EmbeddedHighlighter::new(Highlighter::new(Markdown, &theme).unwrap());
        highlighter
            .register(Highlighter::with_mode(Ini, &theme, Mode::Combined).unwrap())
            .unwrap();
        highlighter
            .register(Highlighter::with_mode(Dotenv, &theme, Mode::Combined).unwrap())
            .unwrap();
        let document = highlighter.highlight_document(source).unwrap();
        assert_eq!(document.layers().len(), 3);
        for (layer, (id, body)) in document.layers()[1..]
            .iter()
            .zip([("ini", "[web]\r\n"), ("dotenv", "HOST=${NAME}\r\n")])
        {
            let tokens = layer.tokens();
            assert_eq!(tokens.metadata().language, id);
            assert_eq!(tokens.source(), body);
            assert_eq!(tokens.syntax_mode(), Some(syntax));
            assert!(tokens.semantic_tokens().is_empty());
        }
    }
}

#[cfg(all(
    feature = "markdown",
    feature = "sh",
    feature = "bash",
    feature = "css",
    feature = "scss"
))]
#[test]
fn fence_aliases_preserve_the_selected_dialect_and_body_coordinates() {
    use lumink::{
        EmbeddedHighlighter, Highlighter, SyntaxMode, Theme, bash::Bash, css::Css,
        markdown::Markdown, scss::Scss, sh::Sh,
    };

    let cases = [
        ("sh", "sh", "echo \"$x\""),
        ("shell", "bash", "[[ \"$x\" == 你好 ]]"),
        ("postcss", "css", ".名 { width: 2px; }"),
        ("scss", "scss", "$x: red; .name { color: $x; }"),
    ];
    let mut source = String::from("🎨\r\n");
    for (alias, _, body) in cases {
        source.push_str(&format!("~~~{alias}\r\n{body}\r\n~~~\r\n"));
    }
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        let theme = Theme {
            vscode_syntax: (syntax == SyntaxMode::Vscode).then(Vec::new),
            ..Theme::default()
        };
        let mut host = EmbeddedHighlighter::new(Highlighter::new(Markdown, &theme).unwrap());
        host.register(Highlighter::new(Sh, &theme).unwrap())
            .unwrap();
        host.register_with_aliases(Highlighter::new(Bash, &theme).unwrap(), &["shell"])
            .unwrap();
        host.register_with_aliases(Highlighter::new(Css, &theme).unwrap(), &["postcss"])
            .unwrap();
        host.register(Highlighter::new(Scss, &theme).unwrap())
            .unwrap();
        let doc = host.highlight_document(&source).unwrap();
        assert_eq!(doc.layers().len(), cases.len() + 1);
        for (layer, (_, id, body)) in doc.layers()[1..].iter().zip(cases) {
            let tokens = layer.tokens();
            assert_eq!(tokens.metadata().language, id);
            assert_eq!(tokens.syntax_mode(), Some(syntax));
            assert_eq!(tokens.source(), format!("{body}\r\n"));
            let range = layer.range();
            assert_eq!(
                &source[range.start as usize..range.end as usize],
                tokens.source()
            );
        }
    }
}

#[cfg(all(
    feature = "markdown",
    feature = "typescript",
    feature = "json",
    feature = "html",
    feature = "vue"
))]
#[test]
fn markdown_templates_delegate_complete_scripts_to_the_registered_parser() {
    use lumink::{
        EmbeddedHighlighter, Highlighter, SyntaxMode, Theme,
        html::Html,
        json::Json,
        markdown::Markdown,
        typescript::{JavaScript, TypeScript},
        vue::Vue,
    };
    let input = concat!(
        "前言 🎨\r\n~~~vue\r\n<template>{{值}}</template>",
        "<script setup lang='ts'>const 值: number = 1;</script>\r\n~~~\r\n",
        "~~~html\r\n<script type=module>console.log('名');</script>",
        "<script type='application/ld+json'>{\"名\":12}</script>",
        "<script type=text/plain>not code</script><script></script>\r\n~~~\r\n"
    );
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        let theme = Theme {
            vscode_syntax: (syntax == SyntaxMode::Vscode).then(Vec::new),
            ..Theme::default()
        };
        let mut host = EmbeddedHighlighter::new(Highlighter::new(Markdown, &theme).unwrap());
        host.register(Highlighter::new(Html, &theme).unwrap())
            .unwrap();
        host.register(Highlighter::new(Vue, &theme).unwrap())
            .unwrap();
        host.register(Highlighter::new(JavaScript::default(), &theme).unwrap())
            .unwrap();
        host.register(Highlighter::new(TypeScript::default(), &theme).unwrap())
            .unwrap();
        host.register(Highlighter::new(Json, &theme).unwrap())
            .unwrap();
        let doc = host.highlight_document(input).unwrap();
        assert_eq!(doc.layers().len(), 6);
        for (language, body) in [
            ("typescript", "const 值: number = 1;"),
            ("javascript", "console.log('名');"),
            ("json", r#"{"名":12}"#),
        ] {
            let layer = doc
                .layers()
                .iter()
                .find(|l| l.tokens().metadata().language == language)
                .unwrap();
            assert_eq!(layer.tokens().source(), body);
            let range = layer.range();
            assert_eq!(&input[range.start as usize..range.end as usize], body);
            assert_eq!(layer.tokens().syntax_mode(), Some(syntax));
        }
    }
}
