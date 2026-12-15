mod vscode_syntax;
mod zed_conformance;

#[test]
fn graphql_only_provides_syntax() {
    use lumink_core::{
        Language, Mode, SyntaxMode, TokenizeError, tokenize_semantic, tokenize_with_syntax,
    };
    use lumink_language_graphql::{Graphql, GraphqlError};
    assert!(Graphql.metadata().legend.token_types.is_empty());
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        let document =
            tokenize_with_syntax(&mut Graphql, "query Q { name }", Mode::Combined, syntax).unwrap();
        assert!(document.semantic_tokens().is_empty());
    }
    assert!(matches!(
        tokenize_semantic(&mut Graphql, "query Q { name }"),
        Err(TokenizeError::Language(GraphqlError::UnsupportedSemantic))
    ));
}

#[test]
fn multiline_strings_keep_complete_native_quote_ranges() {
    use lumink_core::{Mode, SyntaxMode, tokenize_with_syntax};
    use lumink_language_graphql::Graphql;
    let source = include_str!("../inputs/multiline.graphql");
    let quotes: Vec<_> = source
        .match_indices("\"\"\"")
        .map(|(start, _)| start)
        .collect();
    assert_eq!(quotes.len(), 10);
    let zed = tokenize_with_syntax(&mut Graphql, source, Mode::Combined, SyntaxMode::Zed).unwrap();
    let vscode =
        tokenize_with_syntax(&mut Graphql, source, Mode::Combined, SyntaxMode::Vscode).unwrap();
    for (index, &[start, end]) in quotes.as_chunks::<2>().0.iter().enumerate() {
        let range = start..end + 3;
        let role = if index == 0 { "string" } else { "comment" };
        assert!(zed.captures().unwrap().iter().any(|capture| {
            capture.range == (range.start as u32..range.end as u32).into()
                && zed.metadata().capture_names[usize::try_from(capture.kind.0).unwrap()] == role
        }));
        let mut runs = vscode
            .vscode_syntax()
            .unwrap()
            .runs()
            .filter(|(span, _)| {
                (span.start as usize) < range.end && (span.end as usize) > range.start
            })
            .peekable();
        assert_eq!(runs.peek().unwrap().0.start as usize, range.start);
        let mut end = range.start;
        for (span, scopes) in runs {
            assert!(scopes.contains(if role == "comment" {
                "comment.block.documentation.graphql"
            } else {
                "string.quoted.triple.graphql"
            }));
            end = span.end as usize;
        }
        assert_eq!(end, range.end);
    }
}
