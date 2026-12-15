use lumink_core::{
    ColorPatch, Language, Mode, StylePatch, SyntaxMode, Theme, VscodeSelector, render_ansi,
    render_html, tokenize, tokenize_with_syntax,
};
use lumink_language_markdown::Markdown;

fn strip_ansi(ansi: &str) -> Vec<u8> {
    let ansi = ansi.as_bytes();
    let mut output = Vec::new();
    let mut offset = 0;
    while offset < ansi.len() {
        if ansi[offset..].starts_with(b"\x1b[") {
            offset += ansi[offset..]
                .iter()
                .position(|&byte| byte == b'm')
                .unwrap()
                + 1;
        } else {
            output.push(ansi[offset]);
            offset += 1;
        }
    }
    output
}

#[test]
fn nested_heading_and_emphasis_keep_exact_unicode_byte_ranges() {
    let source = "# Héllo *world* #\n";
    let document = tokenize(&mut Markdown, source, Mode::Combined).unwrap();
    let captures: Vec<_> = document
        .captures()
        .unwrap()
        .iter()
        .map(|capture| {
            (
                Markdown.metadata().capture_names[capture.kind.0 as usize],
                capture.range,
            )
        })
        .collect();
    assert!(captures.contains(&("title.markup", (0..19).into())));
    assert!(captures.contains(&("emphasis.markup", (9..16).into())));
    assert_eq!(&source[9..16], "*world*");
}

#[test]
fn fenced_code_does_not_emit_inline_emphasis_inside_the_fence() {
    let source = "```md\n*raw*\n```\n\n*live*\n";
    let document = tokenize(&mut Markdown, source, Mode::Combined).unwrap();
    let ranges: Vec<_> = document
        .captures()
        .unwrap()
        .iter()
        .filter(|capture| {
            Markdown.metadata().capture_names[capture.kind.0 as usize] == "emphasis.markup"
        })
        .map(|capture| &source[capture.range.start as usize..capture.range.end as usize])
        .collect();
    assert_eq!(ranges, ["*live*"]);
}

#[test]
fn themes_style_markdown_and_render_source_in_both_syntax_modes() {
    let source = "# Héllo *world* & <\r\n";
    let heading = StylePatch {
        foreground: ColorPatch::Set([10, 20, 30, 255]),
        ..StylePatch::default()
    };
    let emphasis = StylePatch {
        foreground: ColorPatch::Set([70, 80, 90, 255]),
        ..StylePatch::default()
    };
    let themes = [
        Theme {
            styles: [("title.markup", heading), ("emphasis.markup", emphasis)]
                .into_iter()
                .collect(),
            ..Theme::default()
        },
        Theme {
            vscode_syntax: Some(vec![
                (
                    VscodeSelector::parse("markup.heading.markdown").unwrap(),
                    heading,
                ),
                (
                    VscodeSelector::parse("markup.italic.markdown").unwrap(),
                    emphasis,
                ),
            ]),
            ..Theme::default()
        },
    ];
    for theme in themes {
        let syntax = theme.syntax_mode();
        let document = tokenize_with_syntax(&mut Markdown, source, Mode::Combined, syntax).unwrap();
        let styled = theme
            .prepare(document.metadata())
            .compose_document(&document)
            .unwrap();
        let reconstructed: String = styled
            .spans()
            .iter()
            .map(|span| &source[span.range.clone()])
            .collect();
        assert_eq!(reconstructed, source, "{syntax:?}");
        let html = render_html(&styled);
        assert!(html.contains("color:#0a141e;"), "{syntax:?}: {html}");
        assert!(html.contains("color:#46505a;"), "{syntax:?}: {html}");
        assert!(html.contains("&amp;"), "{syntax:?}: {html}");
        assert!(html.contains("&lt;"), "{syntax:?}: {html}");
        assert!(html.contains("&#13;"), "{syntax:?}: {html}");
        let ansi = render_ansi(&styled);
        assert_eq!(strip_ansi(&ansi), source.as_bytes(), "{syntax:?}");
        assert!(ansi.contains("38;2;10;20;30m"), "{syntax:?}: {ansi:?}");
        assert!(ansi.contains("38;2;70;80;90m"), "{syntax:?}: {ansi:?}");
    }
}

#[test]
fn empty_and_nul_sources_reach_renderers_in_both_syntax_modes() {
    for source in ["", "before\0after\r\n"] {
        for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
            let document =
                tokenize_with_syntax(&mut Markdown, source, Mode::Combined, syntax).unwrap();
            let theme = match syntax {
                SyntaxMode::Zed => Theme::default(),
                SyntaxMode::Vscode => Theme {
                    vscode_syntax: Some(Vec::new()),
                    ..Theme::default()
                },
            };
            let styled = theme
                .prepare(document.metadata())
                .compose_document(&document)
                .unwrap();
            let rendered_source = source.replace('\0', "\u{fffd}");
            assert_eq!(
                strip_ansi(&render_ansi(&styled)),
                rendered_source.as_bytes()
            );
            let html = render_html(&styled);
            if source.contains('\0') {
                assert!(html.contains('\u{fffd}'));
            } else {
                assert_eq!(html, "<pre><code></code></pre>");
            }
        }
    }
}
