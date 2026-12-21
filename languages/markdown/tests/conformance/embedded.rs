use lumink_core::{
    EmbeddedHighlighter, EmbeddedRegion, Highlighter, Language, Mode, SyntaxMode, Theme,
};
use lumink_language_markdown::Markdown;
use lumink_test_support::fixtures::{self, Input};

fn inputs() -> impl Iterator<Item = Input> {
    ["", "syntax"]
        .into_iter()
        .flat_map(|group| fixtures::inputs(env!("CARGO_MANIFEST_DIR"), group, &["md"]))
}

#[test]
fn embedded_highlighting_preserves_the_complete_host_token_streams() {
    let corpus: Vec<_> = inputs().collect();
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        let theme = Theme {
            vscode_syntax: (syntax == SyntaxMode::Vscode).then(Vec::new),
            ..Theme::default()
        };
        let bind = || Highlighter::with_mode(Markdown, &theme, Mode::Combined).unwrap();
        let mut ordinary = bind();
        let mut embedded = EmbeddedHighlighter::new(bind());

        for Input { name, source, .. } in &corpus {
            let ordinary = ordinary
                .highlight_document(source)
                .unwrap_or_else(|error| panic!("{name} {syntax:?} ordinary highlighting: {error}"));
            let embedded = embedded
                .highlight_document(source)
                .unwrap_or_else(|error| panic!("{name} {syntax:?} embedded highlighting: {error}"));
            let root = &embedded.layers()[0];
            let actual = root.tokens();
            let expected = ordinary.tokens();
            assert_eq!(
                root.range(),
                (0..source.len() as u32).into(),
                "{name} {syntax:?}"
            );
            assert_eq!(actual.source(), expected.source(), "{name} {syntax:?}");
            assert_eq!(
                actual.metadata().language,
                expected.metadata().language,
                "{name}"
            );
            assert_eq!(actual.syntax_mode(), Some(syntax), "{name}");
            assert_eq!(
                actual.semantic_tokens(),
                expected.semantic_tokens(),
                "{name} {syntax:?} semantic tokens"
            );
            match syntax {
                SyntaxMode::Zed => assert_eq!(
                    actual.captures().unwrap(),
                    expected.captures().unwrap(),
                    "{name} Zed captures"
                ),
                SyntaxMode::Vscode => assert_eq!(
                    actual.vscode_syntax().unwrap().runs().collect::<Vec<_>>(),
                    expected.vscode_syntax().unwrap().runs().collect::<Vec<_>>(),
                    "{name} TextMate byte ranges and scope stacks"
                ),
            }
        }
    }
}

fn direct_regions<'source>(
    name: &str,
    source: &'source str,
    syntax: SyntaxMode,
) -> Vec<EmbeddedRegion<'source>> {
    // The language hook also exposes regions for unregistered IDs in emission order.
    let collect = |mode| {
        Markdown
            .collect_embedded_tokens(source, mode, syntax)
            .unwrap_or_else(|| panic!("{name} {syntax:?} requires a specialized collector"))
            .unwrap_or_else(|error| panic!("{name} {syntax:?} embedded collection: {error}"))
            .embedded
    };
    let regions = collect(Mode::Combined);
    assert_eq!(collect(Mode::SemanticOnly), regions, "{name} {syntax:?}");
    regions
}

#[test]
fn direct_fence_regions_match_across_host_syntax_modes() {
    for Input { name, source, .. } in inputs() {
        let zed = direct_regions(&name, &source, SyntaxMode::Zed);
        let textmate = direct_regions(&name, &source, SyntaxMode::Vscode);
        assert_eq!(zed, textmate, "{name}");
    }
}

#[test]
fn direct_fence_regions_keep_unicode_crlf_bodies_in_source_order() {
    let source = concat!(
        "# 标题 😀\r\n\r\n",
        "~~~unknown-language title\r\n原始\r\n内容\r\n~~~\r\n\r\n",
        "```\r\nno language\r\n```\r\n\r\n",
        "```rust\r\nlet 名 = \"😀\";\r\n```\r\n",
    );
    let expected = [
        ("unknown-language", "原始\r\n内容\r\n"),
        ("rust", "let 名 = \"😀\";\r\n"),
    ]
    .map(|(language_id, body)| {
        let start = source.find(body).unwrap();
        EmbeddedRegion {
            language_id,
            range: (start as u32..(start + body.len()) as u32).into(),
        }
    });
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        assert_eq!(
            direct_regions("multiple fences", source, syntax),
            expected,
            "{syntax:?}"
        );
    }
}
