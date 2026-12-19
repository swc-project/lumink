use lumink_core::{Mode, SyntaxMode, tokenize_with_syntax};
use lumink_language_markdown::Markdown;

#[test]
fn complete_textmate_stacks_for_each_input() {
    for group in ["syntax"] {
        for input in
            lumink_test_support::fixtures::inputs(env!("CARGO_MANIFEST_DIR"), group, &["md"])
        {
            lumink_test_support::textmate::compare_input(&input, &mut Markdown);
        }
    }
}

#[test]
fn empty_and_blank_sources_preserve_root_without_line_endings() {
    for source in ["", " \t", "\r\n \t\r\n\r\n"] {
        let document = tokenize_with_syntax(
            &mut Markdown::new(),
            source,
            Mode::Combined,
            SyntaxMode::Vscode,
        )
        .unwrap();
        let mut covered = vec![false; source.len()];
        for (range, scopes) in document.vscode_syntax().unwrap().runs() {
            assert_eq!(scopes, &["text.html.markdown"][..]);
            covered[range.start as usize..range.end as usize].fill(true);
        }
        assert_eq!(
            covered,
            source
                .bytes()
                .map(|byte| !matches!(byte, b'\r' | b'\n'))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn multiline_link_fields_exclude_the_quote_prefix() {
    let source = "> [first\r\n> second](url \"two\r\n> lines\")\r\n";
    let document =
        tokenize_with_syntax(&mut Markdown, source, Mode::Combined, SyntaxMode::Vscode).unwrap();
    let scopes_at = |needle: &str| {
        let byte = source.find(needle).unwrap() as u32;
        document
            .vscode_syntax()
            .unwrap()
            .runs()
            .find_map(|(range, scopes)| range.contains(&byte).then_some(scopes))
            .unwrap()
    };
    assert!(scopes_at("second").contains("string.other.link.title.markdown"));
    assert!(scopes_at("lines").contains("string.other.link.description.title.markdown"));
    for prefix in ["> second", "> lines"] {
        assert_eq!(
            scopes_at(prefix).to_vec(),
            [
                "text.html.markdown",
                "markup.quote.markdown",
                "punctuation.definition.quote.begin.markdown"
            ]
        );
    }
}

#[test]
fn nested_continuations_reopen_outer_scopes_before_link_fields() {
    let source = "> - A **[first\n>   second](<a&amp;b>)**\n";
    let document =
        tokenize_with_syntax(&mut Markdown, source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap();
    let offset = source.find("amp").unwrap() as u32;
    let (_, scopes) = document
        .vscode_syntax()
        .unwrap()
        .runs()
        .find(|(range, _)| range.contains(&offset))
        .unwrap();
    assert_eq!(
        scopes.to_vec(),
        [
            "text.html.markdown",
            "markup.quote.markdown",
            "markup.list.unnumbered.markdown",
            "meta.paragraph.markdown",
            "markup.bold.markdown",
            "meta.link.inline.markdown",
            "markup.underline.link.markdown",
            "constant.character.entity.named.amp.html",
        ]
    );
}
