mod support;

use std::{cell::Cell, convert::Infallible};

use lumink_core::{
    ColorPatch, Highlighter, InvalidOutput, Language, LanguageMetadata, Mode, PositionEncoding,
    Selector, StylePatch, SyntaxMode, Theme, TokenStreams, TokenizeError, VscodeSelector,
    VscodeSyntaxBuilder, encode_semantic_tokens, render_ansi, render_html, tokenize_semantic,
};
use support::{Fixture, capture, token};

struct LanguageProbe {
    analyses: Cell<usize>,
}

impl Language for LanguageProbe {
    type Error = Infallible;

    fn metadata(&self) -> &'static LanguageMetadata {
        Fixture(None).metadata()
    }

    fn collect_tokens(&mut self, _: &str, mode: Mode) -> Result<TokenStreams, Self::Error> {
        self.analyses.set(self.analyses.get() + 1);
        let semantic = if mode == Mode::SyntaxOnly {
            Vec::new()
        } else {
            vec![token(0, 3, 0, 1)]
        };
        Ok(match mode {
            Mode::SyntaxOnly | Mode::Combined => TokenStreams::Zed {
                captures: vec![capture(0, 3, 0)],
                semantic,
            },
            Mode::SemanticOnly => TokenStreams::SemanticOnly { semantic },
        })
    }

    fn collect_semantic_tokens(
        &mut self,
        _: &str,
    ) -> Result<Vec<lumink_core::SemanticToken>, Self::Error> {
        self.analyses.set(self.analyses.get() + 1);
        Ok(vec![token(0, 3, 1, 0)])
    }

    fn collect_vscode_tokens(
        &mut self,
        source: &str,
        mode: Mode,
    ) -> Option<Result<TokenStreams, Self::Error>> {
        self.analyses.set(self.analyses.get() + 1);
        let mut syntax = VscodeSyntaxBuilder::new();
        syntax.push_layer((0..source.len() as u32).into(), &["source.test"]);
        let scope = if source.starts_with("let") {
            &["keyword.test"]
        } else {
            &["variable.other.test"]
        };
        syntax.push_layer((0..3).into(), scope);
        Some(Ok(TokenStreams::Vscode {
            syntax: syntax.finish(source).unwrap(),
            semantic: if mode == Mode::SyntaxOnly {
                Vec::new()
            } else {
                vec![token(0, 3, 0, 1)]
            },
        }))
    }
}

#[test]
fn one_analysis_feeds_display_and_encoding_without_borrowing_the_highlighter() {
    let mut language = LanguageProbe {
        analyses: Cell::new(0),
    };
    let mut highlighter =
        Highlighter::with_mode(&mut language, &Theme::default(), Mode::Combined).unwrap();
    let first = highlighter.highlight_document("名\r\n").unwrap();
    let second = highlighter.highlight_document("字\n").unwrap();
    drop(highlighter);

    assert_eq!(language.analyses.get(), 2);
    assert_eq!(first.tokens().source(), "名\r\n");
    assert_eq!(second.tokens().source(), "字\n");
    assert_eq!(render_ansi(first.styled()), "名\r\n");
    assert_eq!(render_ansi(second.styled()), "字\n");
    assert_eq!(
        render_html(first.styled()),
        "<pre><code>名&#13;\n</code></pre>"
    );
    assert_eq!(
        encode_semantic_tokens(first.tokens(), PositionEncoding::Utf16).unwrap(),
        [0, 0, 1, 0, 1]
    );
    assert_eq!(language.analyses.get(), 2);
}

#[test]
fn textmate_theme_selects_its_collector_and_owns_its_prepared_styles() {
    let mut theme = Theme {
        vscode_syntax: Some(vec![(
            VscodeSelector::parse("source.test variable.other.test").unwrap(),
            StylePatch {
                foreground: ColorPatch::Set([9, 8, 7, 255]),
                ..StylePatch::default()
            },
        )]),
        ..Theme::default()
    };
    let mut language = LanguageProbe {
        analyses: Cell::new(0),
    };
    let mut highlighter = Highlighter::with_mode(&mut language, &theme, Mode::Combined).unwrap();
    theme.vscode_syntax = None;
    drop(theme);
    let output = highlighter.highlight_document("名").unwrap();
    assert_eq!(output.tokens().syntax_mode(), Some(SyntaxMode::Vscode));
    assert_eq!(
        output.styled().spans()[0].style.foreground,
        Some([9, 8, 7, 255])
    );
    assert_eq!(render_ansi(output.styled()), "\x1b[38;2;9;8;7m名\x1b[0m");
    drop(highlighter);
    assert_eq!(language.analyses.get(), 1);
}

#[test]
fn semantic_only_coloring_does_not_request_the_themes_syntax() {
    let theme = Theme {
        vscode_syntax: Some(vec![]),
        ..Theme::default()
    };
    let mut highlighter = Highlighter::with_mode(
        Fixture(Some(TokenStreams::SemanticOnly {
            semantic: vec![token(0, 1, 0, 0)],
        })),
        &theme,
        Mode::SemanticOnly,
    )
    .unwrap();
    let output = highlighter.highlight_document("x").unwrap();
    assert_eq!(output.tokens().mode(), Mode::SemanticOnly);
    assert_eq!(output.tokens().syntax_mode(), None);
    assert_eq!(render_ansi(output.styled()), "x");
}

#[cfg(debug_assertions)]
#[test]
fn highlighter_preserves_the_language_output_checks() {
    for (streams, expected) in [
        (
            TokenStreams::SemanticOnly { semantic: vec![] },
            InvalidOutput::WrongOutputMode {
                requested: Mode::Combined,
                returned: Mode::SemanticOnly,
            },
        ),
        (
            TokenStreams::Zed {
                captures: vec![capture(0, 2, 0)],
                semantic: vec![],
            },
            InvalidOutput::CaptureRange(0),
        ),
        (
            TokenStreams::Zed {
                captures: vec![],
                semantic: vec![token(0, 1, 9, 0)],
            },
            InvalidOutput::SemanticType(0),
        ),
    ] {
        let mut highlighter =
            Highlighter::with_mode(Fixture(Some(streams)), &Theme::default(), Mode::Combined)
                .unwrap();
        assert!(
            matches!(highlighter.highlight_document("x"), Err(TokenizeError::Invalid(actual)) if actual == expected)
        );
    }
}

#[test]
fn unsupported_syntax_is_rejected_in_every_build() {
    let theme = Theme {
        vscode_syntax: Some(vec![]),
        ..Theme::default()
    };
    let mut highlighter = Highlighter::with_mode(Fixture(None), &theme, Mode::Combined).unwrap();
    assert!(matches!(
        highlighter.highlight_document("x"),
        Err(TokenizeError::Invalid(InvalidOutput::UnsupportedSyntax(
            SyntaxMode::Vscode
        )))
    ));
    let mut html = Highlighter::new(Fixture(None), &theme).unwrap();
    assert!(matches!(
        html.highlight_html("x"),
        Err(TokenizeError::Invalid(InvalidOutput::UnsupportedSyntax(
            SyntaxMode::Vscode
        )))
    ));
}

#[test]
fn direct_html_matches_composition_for_overlapping_captures() {
    let mut theme = Theme {
        document_style: StylePatch {
            foreground: ColorPatch::Set([1, 2, 3, 255]),
            underline: Some(true),
            ..StylePatch::default()
        },
        ..Theme::default()
    };
    theme.styles.insert(
        "variable",
        StylePatch {
            foreground: ColorPatch::Set([4, 5, 6, 128]),
            ..StylePatch::default()
        },
    );
    theme.styles.insert(
        "variable.parameter",
        StylePatch {
            foreground: ColorPatch::Document,
            ..StylePatch::default()
        },
    );
    let cases = [
        // Crossing ranges, nesting, equal starts and later emission on a tie.
        vec![
            capture(0, 9, 1),
            capture(0, 4, 0),
            capture(1, 2, 2),
            capture(2, 6, 1),
            capture(3, 5, 1),
            capture(3, 5, 0),
        ],
        // Equal resolved styles merge across different capture kinds.
        vec![capture(0, 2, 0), capture(2, 4, 2), capture(5, 9, 0)],
        vec![],
    ];
    for special in [StylePatch::default(), theme.styles["variable"]] {
        theme.styles.insert("variable.special", special);
        for captures in &cases {
            let language = || {
                Fixture(Some(TokenStreams::Zed {
                    captures: captures.clone(),
                    semantic: vec![],
                }))
            };
            let source = "<&ab>\r\n\0c";
            let expected = Highlighter::new(language(), &theme)
                .unwrap()
                .highlight_document(source)
                .unwrap();
            let mut direct = Highlighter::new(language(), &theme).unwrap();
            assert_eq!(
                direct.highlight_html(source).unwrap(),
                render_html(expected.styled())
            );
        }
    }
}

#[test]
fn cached_html_tags_preserve_text_on_both_sides_of_an_escape() {
    let mut theme = Theme::default();
    for (name, color) in [
        ("variable", [1, 2, 3, 255]),
        ("variable.parameter", [4, 5, 6, 128]),
        ("variable.special", [7, 8, 9, 255]),
    ] {
        theme.styles.insert(
            name,
            StylePatch {
                foreground: ColorPatch::Set(color),
                ..StylePatch::default()
            },
        );
    }

    // Move the escape across the scanner's block boundary. The adjacent
    // RGB spans can be copied whole, even when the text is multibyte.
    for padding in 0..32 {
        let prefix = "x".repeat(padding);
        let source = format!("{prefix}前&後0123456789abcdef");
        let start = prefix.len() as u32;
        let language = Fixture(Some(TokenStreams::Zed {
            captures: vec![
                capture(start, start + 3, 0),
                capture(start + 3, start + 4, 1),
                capture(start + 4, start + 7, 2),
            ],
            semantic: vec![],
        }));
        let mut highlighter = Highlighter::new(language, &theme).unwrap();
        assert_eq!(
            highlighter.highlight_html(&source).unwrap(),
            format!(
                "<pre><code>{prefix}\
                 <span style=\"color:#010203;\">前</span>\
                 <span style=\"color:#04050680;\">&amp;</span>\
                 <span style=\"color:#070809;\">後</span>\
                 0123456789abcdef</code></pre>"
            )
        );
    }
}

#[test]
fn semantic_overlays_keep_distinct_syntax_colors_across_documents() {
    struct ManyColors;

    impl Language for ManyColors {
        type Error = Infallible;

        fn metadata(&self) -> &'static LanguageMetadata {
            &LanguageMetadata {
                language: "colors",
                capture_names: &[
                    "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p",
                    "q", "r",
                ],
                legend: lumink_core::Legend {
                    token_types: &["class"],
                    token_modifiers: &[],
                },
                modes: &[Mode::Combined],
                semantic_fallbacks: &[],
            }
        }

        fn collect_tokens(&mut self, source: &str, _: Mode) -> Result<TokenStreams, Self::Error> {
            let captures = source
                .bytes()
                .enumerate()
                .map(|(index, byte)| {
                    let start = index as u32;
                    capture(start, start + 1, u32::from(byte - b'a'))
                })
                .collect();
            Ok(TokenStreams::Zed {
                captures,
                semantic: vec![token(0, source.len() as u32, 0, 0)],
            })
        }
    }

    // One semantic token crosses enough syntax styles to exercise both
    // palette growth and replacement in the semantic style cache.
    let mut theme = Theme::default();
    for &name in ManyColors.metadata().capture_names {
        theme.styles.insert(
            name,
            StylePatch {
                foreground: ColorPatch::Set([name.as_bytes()[0], 0, 0, 255]),
                ..StylePatch::default()
            },
        );
    }
    theme.semantic_rules.push((
        Selector::parse("class").unwrap(),
        StylePatch {
            bold: Some(true),
            ..StylePatch::default()
        },
    ));
    let mut highlighter = Highlighter::with_mode(ManyColors, &theme, Mode::Combined).unwrap();
    for source in ["abcdefghijklmnopqra", "rqaia"] {
        let doc = highlighter.highlight_document(source).unwrap();
        assert_eq!(doc.styled().spans().len(), source.len());
        for (span, byte) in doc.styled().spans().iter().zip(source.bytes()) {
            assert_eq!(span.style.foreground, Some([byte, 0, 0, 255]));
            assert_eq!(span.style.bold, Some(true));
        }
        assert_eq!(
            highlighter.highlight_html(source).unwrap(),
            render_html(doc.styled())
        );
    }
}

#[test]
fn direct_renderers_respect_the_bound_vocabulary_and_mode_on_reuse() {
    let mut theme = Theme::default();
    let accent = StylePatch {
        italic: Some(true),
        ..StylePatch::default()
    };
    theme.styles.insert("variable", accent);
    theme.semantic_rules.push((
        Selector::parse("parameter").unwrap(),
        StylePatch {
            bold: Some(true),
            ..StylePatch::default()
        },
    ));
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        if syntax == SyntaxMode::Vscode {
            theme.vscode_syntax = Some(vec![(
                VscodeSelector::parse("source.test variable").unwrap(),
                accent,
            )]);
        }
        for mode in [Mode::SyntaxOnly, Mode::Combined, Mode::SemanticOnly] {
            let mut probe = LanguageProbe {
                analyses: Cell::new(0),
            };
            let mut highlighter = Highlighter::with_mode(&mut probe, &theme, mode).unwrap();
            // The same prefix ID maps to different scopes on the second call.
            for source in ["名\r\n<&>", "let\0"] {
                let expected = highlighter.highlight_document(source).unwrap();
                assert_eq!(
                    highlighter.highlight_html(source).unwrap(),
                    render_html(expected.styled())
                );
                assert_eq!(
                    highlighter.highlight_ansi(source).unwrap(),
                    render_ansi(expected.styled())
                );
            }
            drop(highlighter);
            assert_eq!(probe.analyses.get(), 6);
        }
    }
}

#[test]
fn borrowed_languages_preserve_the_dedicated_semantic_override() {
    let mut language = LanguageProbe {
        analyses: Cell::new(0),
    };
    let mut borrowed = &mut language;
    let output = tokenize_semantic(&mut borrowed, "名").unwrap();
    assert_eq!(output.semantic_tokens(), &[token(0, 3, 1, 0)]);
    assert_eq!(language.analyses.get(), 1);
}

#[test]
fn overlay_leaves_the_document_background_to_the_host() {
    let background = [10, 20, 30, 255];
    let foreground = [40, 50, 60, 255];
    let mut theme = Theme {
        document_style: StylePatch {
            foreground: ColorPatch::Set(foreground),
            background: ColorPatch::Set(background),
            ..StylePatch::default()
        },
        ..Theme::default()
    };
    theme.styles.insert(
        "variable",
        StylePatch {
            background: ColorPatch::Set(background),
            ..StylePatch::default()
        },
    );
    theme.semantic_rules.push((
        Selector::parse("parameter").unwrap(),
        StylePatch {
            background: ColorPatch::Document,
            ..StylePatch::default()
        },
    ));
    let language = || {
        Fixture(Some(TokenStreams::Zed {
            captures: vec![capture(1, 3, 0)],
            semantic: vec![token(2, 3, 0, 0)],
        }))
    };
    let mut regular = Highlighter::with_mode(language(), &theme, Mode::Combined).unwrap();
    let output = regular.highlight_document("abc").unwrap();
    assert_eq!(output.styled().foreground(), Some(foreground));
    assert_eq!(output.styled().background(), Some(background));
    assert_eq!(output.styled().spans().len(), 1);
    assert_eq!(
        output.styled().spans()[0].style.background,
        Some(background)
    );

    let mut overlay = Highlighter::with_mode(language(), &theme, Mode::Combined).unwrap();
    let over = overlay.highlight_overlay("abc").unwrap();
    assert_eq!(over.styled().foreground(), output.styled().foreground());
    assert_eq!(over.styled().background(), output.styled().background());
    assert_eq!(over.tokens().captures(), output.tokens().captures());
    assert_eq!(
        over.tokens().semantic_tokens(),
        output.tokens().semantic_tokens()
    );
    assert_eq!(
        over.styled()
            .spans()
            .iter()
            .map(|span| (
                span.range.clone(),
                span.style.background,
                span.style.foreground
            ))
            .collect::<Vec<_>>(),
        [
            (0..1, None, Some(foreground)),
            (1..2, Some(background), Some(foreground)),
            (2..3, None, Some(foreground)),
        ],
    );
}

#[test]
fn new_opts_out_of_semantics_in_both_vocabularies() {
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        let theme = Theme {
            vscode_syntax: (syntax == SyntaxMode::Vscode).then(Vec::new),
            ..Theme::default()
        };
        let mut language = LanguageProbe {
            analyses: Cell::new(0),
        };
        let output = Highlighter::new(&mut language, &theme)
            .unwrap()
            .highlight_document("名")
            .unwrap();
        assert_eq!(output.tokens().mode(), Mode::SyntaxOnly);
        assert_eq!(output.tokens().syntax_mode(), Some(syntax));
        assert!(output.tokens().semantic_tokens().is_empty());
        let combined = Highlighter::with_mode(&mut language, &theme, Mode::Combined)
            .unwrap()
            .highlight_document("名")
            .unwrap();
        assert_eq!(combined.tokens().semantic_tokens(), [token(0, 3, 0, 1)]);
        assert_eq!(language.analyses.get(), 2);
    }
}
