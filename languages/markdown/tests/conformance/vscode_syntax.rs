use lumink_core::{Mode, ScopeStack, SyntaxMode, TokenizedDocument, tokenize_with_syntax};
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

fn scopes_at<'a>(document: &'a TokenizedDocument<'_>, needle: &str) -> ScopeStack<'a> {
    let byte = document.source().find(needle).unwrap() as u32;
    document
        .vscode_syntax()
        .unwrap()
        .runs()
        .find_map(|(range, scopes)| range.contains(&byte).then_some(scopes))
        .unwrap()
}

#[test]
fn multiline_link_fields_exclude_the_quote_prefix() {
    let source = "> [first\r\n> second](url \"two\r\n> lines\")\r\n";
    let document =
        tokenize_with_syntax(&mut Markdown, source, Mode::Combined, SyntaxMode::Vscode).unwrap();
    assert!(scopes_at(&document, "second").contains("string.other.link.title.markdown"));
    assert!(scopes_at(&document, "lines").contains("string.other.link.description.title.markdown"));
    for prefix in ["> second", "> lines"] {
        assert_eq!(
            scopes_at(&document, prefix).to_vec(),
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
    assert_eq!(
        scopes_at(&document, "amp").to_vec(),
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

#[test]
fn nested_items_can_share_a_line_with_the_outer_marker() {
    let source = "- - [x] done\n  - two\nout";
    let document =
        tokenize_with_syntax(&mut Markdown, source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap();
    let list = "markup.list.unnumbered.markdown";
    let marker = "punctuation.definition.list.begin.markdown";
    let root = "text.html.markdown";
    assert_eq!(scopes_at(&document, "- -").to_vec(), [root, list, marker]);
    assert_eq!(
        scopes_at(&document, "- [").to_vec(),
        [root, list, list, marker]
    );
    assert_eq!(scopes_at(&document, "  -").to_vec(), [root, list]);
    assert_eq!(
        scopes_at(&document, "out").to_vec(),
        [root, "meta.paragraph.markdown"]
    );
}

#[test]
fn html_comment_delimiters_do_not_overlap() {
    let root = "text.html.markdown";
    let comment = "comment.block.html";
    let marker = "punctuation.definition.comment.html";
    for source in ["<!-->", "<!--->", "<!---->", "<!--x-->"] {
        let document =
            tokenize_with_syntax(&mut Markdown, source, Mode::SyntaxOnly, SyntaxMode::Vscode)
                .unwrap();
        assert_eq!(scopes_at(&document, "--").to_vec(), [root, comment, marker]);
        let end = scopes_at(&document, ">");
        if matches!(source, "<!-->" | "<!--->") {
            assert_eq!(end.to_vec(), [root, comment]);
        } else {
            assert_eq!(end.to_vec(), [root, comment, marker]);
        }
    }
}
