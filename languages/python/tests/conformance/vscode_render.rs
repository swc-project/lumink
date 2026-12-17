use lumink_core::{
    Highlighter, Mode, Style, SyntaxMode, Theme, render_ansi, render_html, tokenize,
    tokenize_with_syntax,
};
use lumink_language_python::Python;
use lumink_theme_compiler::ThemeSource;

const SOURCE: &str = include_str!("../inputs/syntax/render.py");

#[test]
fn comments_do_not_change_argument_unpacking_colors() {
    let source = include_str!("../inputs/syntax/comments.py");
    let bytes = ThemeSource::from_json(
        br##"{
            "name": "Operator roles",
            "syntax.mode": "vscode",
            "document": {},
            "syntax": {
                "keyword.operator.arithmetic.python": "#100000",
                "keyword.operator.unpacking.arguments.python": "#200000"
            }
        }"##,
    )
    .unwrap()
    .compile()
    .unwrap();
    let theme = Theme::from_bytes(&bytes).unwrap();
    let mut highlighter = Highlighter::with_mode(Python, &theme, Mode::Combined).unwrap();
    let document = highlighter.highlight_document(source).unwrap();
    for (argument, width) in [("*items", 1), ("**options", 2)] {
        let start = source.find(argument).unwrap();
        for offset in start..start + width {
            let span = document
                .styled()
                .spans()
                .iter()
                .find(|span| span.range.contains(&offset))
                .unwrap();
            assert_eq!(span.style.foreground, Some([0x20, 0, 0, 255]));
        }
    }
}

#[test]
fn compiled_theme_matches_parent_scopes_and_preserves_all_fields_under_semantics() {
    let bytes = ThemeSource::from_json(include_bytes!("../inputs/syntax/context-theme.json"))
        .unwrap()
        .compile()
        .unwrap();
    let theme = Theme::from_bytes(&bytes).unwrap();
    assert_eq!(theme.syntax_mode(), SyntaxMode::Vscode);
    let document =
        tokenize_with_syntax(&mut Python, SOURCE, Mode::Combined, theme.syntax_mode()).unwrap();
    let prepared = theme.prepare(document.metadata());
    let zed = tokenize(&mut Python, SOURCE, Mode::Combined).unwrap();
    assert!(prepared.compose(&zed).is_err());
    let styled = prepared.compose_document(&document).unwrap();
    let style_at = |offset| {
        styled
            .spans()
            .iter()
            .find(|span| span.range.contains(&offset))
            .unwrap()
            .style
    };
    let root = Style {
        foreground: Some([0x30, 0x30, 0x30, 255]),
        background: Some([0x40, 0x40, 0x40, 255]),
        bold: Some(true),
        italic: Some(true),
        underline: Some(true),
        strikethrough: Some(true),
    };
    assert_eq!(style_at(0), root);
    assert_eq!(
        style_at(SOURCE.find("choose").unwrap()),
        Style {
            foreground: Some([0xd0, 0x10, 0x20, 255]),
            background: Some([0x70, 0x80, 0x90, 255]),
            bold: Some(false),
            italic: Some(false),
            underline: Some(true),
            strikethrough: Some(false),
        }
    );
    let parameters = Style {
        foreground: Some([0x10, 0x20, 0x30, 255]),
        background: Some([0x20, 0x30, 0x40, 255]),
        bold: Some(false),
        italic: Some(false),
        underline: Some(true),
        strikethrough: Some(false),
    };
    assert_eq!(style_at(SOURCE.find('(').unwrap()), parameters);
    assert_eq!(
        style_at(SOURCE.find("value").unwrap()),
        Style {
            foreground: Some([0xe0, 0x30, 0x40, 255]),
            bold: Some(true),
            strikethrough: Some(true),
            ..parameters
        }
    );
    assert_eq!(
        style_at(SOURCE.find("int").unwrap()),
        Style {
            foreground: Some([0x33, 0x44, 0x55, 255]),
            ..parameters
        }
    );
    let generic = Style {
        foreground: Some([0x60, 0x90, 0xc0, 255]),
        background: Some([0xa0, 0xb0, 0xc0, 255]),
        bold: Some(true),
        italic: Some(false),
        underline: Some(false),
        strikethrough: Some(true),
    };
    assert_eq!(style_at(SOURCE.find("unknown").unwrap()), generic);
    assert_eq!(
        style_at(SOURCE.rfind("choose").unwrap()),
        Style {
            foreground: Some([0xd0, 0x10, 0x20, 255]),
            ..generic
        }
    );
    assert_eq!(
        style_at(SOURCE.rfind('3').unwrap()),
        Style {
            foreground: Some([0x11, 0x22, 0x33, 255]),
            background: Some([0x22, 0x33, 0x44, 255]),
            bold: Some(false),
            italic: Some(true),
            underline: Some(true),
            strikethrough: Some(false),
        }
    );
    let mut cursor = 0;
    for span in styled.spans() {
        assert_eq!(span.range.start, cursor);
        cursor = span.range.end;
    }
    assert_eq!(cursor, SOURCE.len());
    for (offset, _) in SOURCE.match_indices('\n') {
        assert_eq!(
            style_at(offset),
            Style {
                foreground: Some([0x10, 0x10, 0x10, 255]),
                background: Some([0x20, 0x20, 0x20, 255]),
                bold: Some(false),
                italic: Some(false),
                underline: Some(false),
                strikethrough: Some(false),
            }
        );
    }
    let html = render_html(&styled);
    assert!(html.contains("background-color:#708090"));
    assert!(html.contains("text-decoration-line:underline line-through"));
    assert!(render_ansi(&styled).contains("38;2;208;16;32"));
}
