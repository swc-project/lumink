mod support;

use lumink_core::{
    Mode, PositionEncoding, Style, Theme, TokenStreams, encode_semantic_tokens, render_ansi,
    render_html, tokenize,
};
use support::{Fixture, capture, token};

#[test]
fn one_analysis_feeds_both_renderers_and_the_independent_encoder() {
    let source = "<&名>\r\n";
    let mut language = Fixture(Some(TokenStreams::Zed {
        captures: vec![capture(0, 6, 0)],
        semantic: vec![token(2, 5, 0, 1)],
    }));
    let document = tokenize(&mut language, source, Mode::Combined).unwrap();
    let mut theme = Theme {
        document_style: Style {
            background: Some([1, 2, 3, 255]),
            underline: Some(true),
            ..Style::default()
        }
        .into(),
        ..Theme::default()
    };
    theme.styles.insert(
        "variable",
        Style {
            foreground: Some([255, 0, 1, 128]),
            ..Style::default()
        }
        .into(),
    );
    theme.semantic_rules.push((
        lumink_core::Selector::parse("parameter.declaration").unwrap(),
        Style {
            bold: Some(true),
            italic: Some(true),
            underline: Some(false),
            strikethrough: Some(true),
            ..Style::default()
        }
        .into(),
    ));
    let styled = theme
        .prepare(document.metadata())
        .compose_document(&document)
        .unwrap();
    assert_eq!(styled.spans().len(), 4);
    assert_eq!(
        render_html(&styled),
        concat!(
            "<pre style=\"background-color:#010203;\"><code>",
            "<span style=\"color:#ff000180;text-decoration-line:underline;\">&lt;&amp;</span>",
            "<span style=\"color:#ff000180;font-weight:bold;font-style:italic;text-decoration-line:line-through;\">名</span>",
            "<span style=\"color:#ff000180;text-decoration-line:underline;\">&gt;</span>",
            "<span style=\"text-decoration-line:underline;\">&#13;\n</span></code></pre>"
        )
    );
    assert_eq!(
        render_ansi(&styled),
        concat!(
            "\x1b[38;2;255;0;1;48;2;1;2;3;4m<&",
            "\x1b[1;3;24;9m名\x1b[22;23;4;29m>\x1b[39m\r\n\x1b[0m"
        )
    );
    assert_eq!(
        encode_semantic_tokens(&document, PositionEncoding::Utf16).unwrap(),
        [0, 2, 1, 0, 1]
    );
    assert_eq!(document.semantic_tokens(), &[token(2, 5, 0, 1)]);
}

#[test]
fn html_uses_two_hex_digits_per_channel_and_omits_only_opaque_alpha() {
    let mut language = Fixture(Some(TokenStreams::SemanticOnly { semantic: vec![] }));
    let doc = tokenize(&mut language, "x", Mode::SemanticOnly).unwrap();
    let theme = Theme {
        document_style: Style {
            foreground: Some([0x0a, 0xbc, 0xde, 0xff]),
            background: Some([0xf0, 0x01, 0x02, 0x00]),
            ..Style::default()
        }
        .into(),
        ..Theme::default()
    };
    let styled = theme
        .prepare(doc.metadata())
        .compose_document(&doc)
        .unwrap();
    assert_eq!(
        render_html(&styled),
        "<pre style=\"color:#0abcde;background-color:#f0010200;\"><code>x</code></pre>"
    );
}

#[test]
fn repeated_html_tags_require_the_entire_style_to_match() {
    let mut language = Fixture(Some(TokenStreams::Zed {
        captures: vec![
            capture(0, 1, 0),
            capture(2, 3, 0),
            capture(3, 4, 1),
            capture(4, 5, 0),
        ],
        semantic: vec![],
    }));
    let doc = tokenize(&mut language, "a &bc", Mode::Combined).unwrap();
    let mut theme = Theme::default();
    let plain = Style {
        foreground: Some([1, 2, 3, 255]),
        ..Style::default()
    };
    let emphasis = Style {
        background: Some([1, 2, 3, 127]),
        italic: Some(true),
        ..plain
    };
    theme.styles.insert("variable", plain.into());
    theme.styles.insert("variable.parameter", emphasis.into());
    let styled = theme
        .prepare(doc.metadata())
        .compose_document(&doc)
        .unwrap();
    assert_eq!(
        render_html(&styled),
        concat!(
            "<pre><code><span style=\"color:#010203;\">a</span> ",
            "<span style=\"color:#010203;\">&amp;</span>",
            "<span style=\"color:#010203;background-color:#0102037f;font-style:italic;\">b</span>",
            "<span style=\"color:#010203;\">c</span></code></pre>"
        )
    );
}

#[test]
fn encodes_mixed_line_endings_blank_lines_and_negotiated_units() {
    let source = "😀中x\r\n\r\n界\ry";
    let mut language = Fixture(Some(TokenStreams::SemanticOnly {
        semantic: vec![token(4, 15, 1, 0), token(16, 17, 0, 1)],
    }));
    let doc = tokenize(&mut language, source, Mode::SemanticOnly).unwrap();
    for (encoding, start, first_len, third_len) in [
        (PositionEncoding::Utf8, 4, 4, 3),
        (PositionEncoding::Utf16, 2, 2, 1),
        (PositionEncoding::Utf32, 1, 2, 1),
    ] {
        assert_eq!(
            encode_semantic_tokens(&doc, encoding).unwrap(),
            [
                0, start, first_len, 1, 0, 2, 0, third_len, 1, 0, 1, 0, 1, 0, 1
            ]
        );
    }
}

#[test]
fn text_escaping_preserves_style_boundaries_and_unicode() {
    let theme = Theme {
        styles: [(
            "variable",
            Style {
                foreground: Some([1, 2, 3, 255]),
                ..Style::default()
            }
            .into(),
        )]
        .into_iter()
        .collect(),
        ..Theme::default()
    };
    for padding in 0..32 {
        let prefix = "a".repeat(padding);
        let left = format!("{prefix}\u{80}<&");
        let middle = "\u{a0}é😀\0\r\u{9f}>";
        let right = "&\u{7f}尾\t\n";
        let source = format!("{left}{middle}{right}");
        let start = left.len() as u32;
        let mut language = Fixture(Some(TokenStreams::Zed {
            captures: vec![capture(start, start + middle.len() as u32, 0)],
            semantic: vec![],
        }));
        let doc = tokenize(&mut language, &source, Mode::SyntaxOnly).unwrap();
        let styled = theme
            .prepare(doc.metadata())
            .compose_document(&doc)
            .unwrap();
        assert_eq!(
            render_html(&styled),
            format!(
                "<pre><code>{prefix}\u{80}&lt;&amp;\
                 <span style=\"color:#010203;\">\u{a0}é😀�&#13;\u{9f}&gt;</span>\
                 &amp;\u{7f}尾\t\n</code></pre>"
            )
        );
        assert_eq!(
            render_ansi(&styled),
            format!("{prefix}�<&\x1b[38;2;1;2;3m\u{a0}é😀�\r�>\x1b[39m&�尾\t\n")
        );
    }
}

#[test]
fn isolated_escapes_and_controls_follow_the_output_format() {
    // Isolate candidates so a neighboring control cannot hide a missed match.
    let mut source = String::new();
    for c in '\0'..='\u{ff}' {
        source.push(c);
        source.push_str("0123456789abcdef");
    }
    let mut language = Fixture(Some(TokenStreams::SemanticOnly { semantic: vec![] }));
    let doc = tokenize(&mut language, &source, Mode::SemanticOnly).unwrap();
    let styled = Theme::default()
        .prepare(doc.metadata())
        .compose_document(&doc)
        .unwrap();
    let expected: String = source
        .chars()
        .map(|c| match c {
            '\0'..='\u{8}' | '\u{b}'..='\u{c}' | '\u{e}'..='\u{1f}' | '\u{7f}'..='\u{9f}' => '�',
            _ => c,
        })
        .collect();
    let html = source
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\r', "&#13;")
        .replace('\0', "�");
    assert_eq!(
        render_html(&styled),
        format!("<pre><code>{html}</code></pre>")
    );
    assert_eq!(render_ansi(&styled), expected);
}

#[test]
fn ansi_preserves_rgb_across_foregrounds_backgrounds_and_resets() {
    let first = Style {
        foreground: Some([1, 20, 255, 255]),
        ..Style::default()
    };
    let second = Style {
        foreground: Some([17, 20, 255, 255]),
        ..first
    };
    let both = Style {
        foreground: Some([1, 20, 255, 128]),
        background: first.foreground,
        bold: Some(true),
        ..Style::default()
    };
    let theme = Theme {
        styles: [
            ("variable", first.into()),
            ("variable.parameter", second.into()),
            ("variable.special", both.into()),
        ]
        .into_iter()
        .collect(),
        ..Theme::default()
    };
    let mut language = Fixture(Some(TokenStreams::Zed {
        captures: vec![
            capture(0, 1, 0),
            capture(1, 2, 1),
            capture(2, 3, 0),
            capture(3, 4, 2),
            capture(5, 6, 0),
        ],
        semantic: vec![],
    }));
    let doc = tokenize(&mut language, "abcd f", Mode::SyntaxOnly).unwrap();
    let styled = theme
        .prepare(doc.metadata())
        .compose_document(&doc)
        .unwrap();
    assert_eq!(
        render_ansi(&styled),
        concat!(
            "\x1b[38;2;1;20;255ma\x1b[38;2;17;20;255mb\x1b[38;2;1;20;255mc",
            "\x1b[48;2;1;20;255;1md\x1b[39;49;22m \x1b[38;2;1;20;255mf\x1b[0m"
        )
    );
}

#[test]
fn handles_empty_output_and_terminal_controls() {
    for source in ["", "\x1b[2J\t<&\r\n"] {
        let mut language = Fixture(Some(TokenStreams::SemanticOnly { semantic: vec![] }));
        let doc = tokenize(&mut language, source, Mode::SemanticOnly).unwrap();
        let styled = Theme::default()
            .prepare(doc.metadata())
            .compose_document(&doc)
            .unwrap();
        assert!(
            encode_semantic_tokens(&doc, PositionEncoding::default())
                .unwrap()
                .is_empty()
        );
        assert_eq!(render_ansi(&styled), source.replace('\x1b', "�"));
        assert_eq!(
            render_html(&styled),
            format!(
                "<pre><code>{}</code></pre>",
                source
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('\r', "&#13;")
            )
        );
    }
}

#[test]
fn overlap_is_lossless_in_relative_records_including_line_continuations() {
    let source = "甲abc\r\n\n乙xy";
    let mut language = Fixture(Some(TokenStreams::SemanticOnly {
        semantic: vec![
            token(0, 14, 0, 0),
            token(3, 13, 1, 1),
            token(3, 4, 0, 1),
            token(12, 13, 1, 0),
        ],
    }));
    let doc = tokenize(&mut language, source, Mode::SemanticOnly).unwrap();
    assert_eq!(
        encode_semantic_tokens(&doc, PositionEncoding::Utf16).unwrap(),
        [
            0, 0, 4, 0, 0, 0, 1, 3, 1, 1, 0, 0, 1, 0, 1, 2, 0, 3, 0, 0, 0, 0, 2, 1, 1, 0, 1, 1, 1,
            0,
        ]
    );
}
