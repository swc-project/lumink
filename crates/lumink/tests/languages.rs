//! Exercise the public language paths with individual features and defaults.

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
