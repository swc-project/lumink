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

#[test]
fn forward_references_in_quoted_headings_keep_their_scope_boundaries() {
    let source = "> ## [手册][API] ##\r\n\r\n[api]: /guide\r\n";
    let document =
        tokenize_with_syntax(&mut Markdown, source, Mode::Combined, SyntaxMode::Vscode).unwrap();
    let title = scopes_at(&document, "手册");
    assert!(title.contains("markup.quote.markdown"));
    assert!(title.contains("entity.name.section.markdown"));
    assert!(title.contains("meta.link.reference.markdown"));
    assert!(scopes_at(&document, "API").contains("constant.other.reference.link.markdown"));
    assert!(!scopes_at(&document, "##\r").contains("entity.name.section.markdown"));
    let destination = scopes_at(&document, "/guide");
    assert!(destination.contains("meta.link.reference.def.markdown"));
    assert!(!destination.contains("markup.quote.markdown"));
}

#[test]
fn list_whitespace_and_literal_ampersands_keep_their_scopes() {
    let source = "- a & b\n \n";
    let document =
        tokenize_with_syntax(&mut Markdown, source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap();
    assert_eq!(
        scopes_at(&document, "&").leaf(),
        Some("meta.other.valid-ampersand.markdown")
    );
    assert_eq!(
        scopes_at(&document, " \n").to_vec(),
        ["text.html.markdown", "markup.list.unnumbered.markdown"]
    );
}

#[test]
fn table_code_preserves_padding_and_escaped_pipes_in_the_source_range() {
    let source = "| key |\r\n| --- |\r\n| ` 中\\|文 ` |\r\n";
    let document =
        tokenize_with_syntax(&mut Markdown, source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap();
    let (range, _) = document
        .vscode_syntax()
        .unwrap()
        .runs()
        .find(|(_, scopes)| scopes.leaf() == Some("markup.inline.raw.string.markdown"))
        .unwrap();
    assert_eq!(
        &source[range.start as usize..range.end as usize],
        " 中\\|文 "
    );
}

#[test]
fn code_in_a_link_resumes_after_the_quote_and_list_prefix() {
    let source = "> - [`a` and `b\r\n>   c`](url) tail";
    let document =
        tokenize_with_syntax(&mut Markdown, source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap();
    let code = scopes_at(&document, "a`");
    assert!(code.contains("string.other.link.title.markdown"));
    assert_eq!(code.leaf(), Some("markup.inline.raw.string.markdown"));
    assert_eq!(scopes_at(&document, "b\r"), code);
    assert_eq!(scopes_at(&document, "c`"), code);
    let start = source.find("b\r").unwrap();
    let mut runs = document
        .vscode_syntax()
        .unwrap()
        .runs()
        .skip_while(|(span, _)| (span.start as usize) < start);
    for (text, leaf) in [
        ("b", "markup.inline.raw.string.markdown"),
        (">", "punctuation.definition.quote.begin.markdown"),
        (" ", "markup.quote.markdown"),
        ("  ", "markup.list.unnumbered.markdown"),
        ("c", "markup.inline.raw.string.markdown"),
        ("`", "punctuation.definition.raw.markdown"),
        ("]", "punctuation.definition.link.title.end.markdown"),
    ] {
        let (range, scopes) = runs.next().unwrap();
        assert_eq!(&source[range.start as usize..range.end as usize], text);
        assert_eq!(scopes.leaf(), Some(leaf), "{text:?}");
    }
    assert_eq!(
        scopes_at(&document, " tail").leaf(),
        Some("meta.paragraph.markdown")
    );
}

#[test]
fn link_fields_keep_their_inner_tokens_and_closing_markers() {
    let source = "[**x**](<u\\*> \"t &amp; z\")";
    let document =
        tokenize_with_syntax(&mut Markdown, source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap();
    let escape = scopes_at(&document, "\\*");
    assert!(escape.contains("markup.underline.link.markdown"));
    assert_eq!(escape.leaf(), Some("constant.character.escape.markdown"));
    let title = "string.other.link.description.title.markdown";
    let entity = scopes_at(&document, "&");
    assert!(entity.contains(title));
    assert!(entity.contains("constant.character.entity.named.amp.html"));
    assert_eq!(entity.leaf(), Some("punctuation.definition.entity.html"));
    assert_eq!(scopes_at(&document, " z").leaf(), Some(title));
    assert_eq!(
        scopes_at(&document, "\")").leaf(),
        Some("punctuation.definition.string.end.markdown")
    );
    assert_eq!(
        scopes_at(&document, ")").leaf(),
        Some("punctuation.definition.metadata.markdown")
    );
}
