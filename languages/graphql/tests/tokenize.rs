use lumink_core::{
    Highlighter, Language, Mode, SyntaxMode, Theme, TokenizeError, tokenize_semantic,
    tokenize_with_syntax,
};
use lumink_language_graphql::{Graphql, GraphqlError};

#[test]
fn semantic_collection_is_unsupported_without_parsing() {
    for source in ["", "query Q { name }", "\"\"\" unfinished 😀"] {
        assert!(matches!(
            tokenize_semantic(&mut Graphql, source),
            Err(TokenizeError::Language(GraphqlError::UnsupportedSemantic))
        ));
    }
    assert_eq!(
        Graphql.collect_tokens("", Mode::SemanticOnly).unwrap_err(),
        GraphqlError::UnsupportedMode
    );
    assert!(Graphql.metadata().legend.token_types.is_empty());
    assert!(Graphql.metadata().legend.token_modifiers.is_empty());
    assert!(Graphql.metadata().semantic_fallbacks.is_empty());
}

#[test]
fn every_unicode_and_crlf_prefix_keeps_valid_original_coordinates() {
    for source in [
        "query Q($name: String = \"café😀\") {\r\n  item(name: $name) { id }\r\n}\r\n",
        "\"\"\"A 产品 😀\r\ndescription\r\n\"\"\"\r\ntype Item { id: ID! }",
        "{ item(text: \"\"\"a \\\"\"\" b\"\"\") }",
    ] {
        for end in source
            .char_indices()
            .map(|(offset, _)| offset)
            .chain([source.len()])
        {
            let prefix = &source[..end];
            for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
                let document = tokenize_with_syntax(&mut Graphql, prefix, Mode::Combined, syntax)
                    .unwrap_or_else(|error| panic!("{syntax:?}, prefix {prefix:?}: {error}"));
                assert_eq!(document.source(), prefix);
                assert!(document.semantic_tokens().is_empty());
                if let Some(captures) = document.captures() {
                    for capture in captures {
                        assert!(
                            prefix
                                .get(capture.range.start as usize..capture.range.end as usize)
                                .is_some()
                        );
                    }
                }
                if let Some(scopes) = document.vscode_syntax() {
                    let mut covered = vec![false; prefix.len()];
                    for (range, _) in scopes.runs() {
                        covered[range.start as usize..range.end as usize].fill(true);
                    }
                    assert_eq!(
                        covered,
                        prefix
                            .bytes()
                            .map(|byte| !matches!(byte, b'\r' | b'\n'))
                            .collect::<Vec<_>>()
                    );
                }
            }
        }
    }
}

#[test]
fn the_single_language_api_renders_ansi_and_html() {
    let theme = Theme::default();
    let source = "{ item(title: \"café😀\") { id } }";
    let mut highlighter = Highlighter::with_mode(Graphql, &theme, Mode::Combined).unwrap();
    let document = highlighter.highlight_document(source).unwrap();
    assert!(lumink_core::render_html(document.styled()).contains("café😀"));
    assert!(lumink_core::render_ansi(document.styled()).contains("café😀"));
}
