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
        syntax.push_layer((0..3).into(), &["variable.other.test"]);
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
    let first = highlighter.highlight("名\r\n").unwrap();
    let second = highlighter.highlight("字\n").unwrap();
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
    let output = highlighter.highlight("名").unwrap();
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
    let output = highlighter.highlight("x").unwrap();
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
            matches!(highlighter.highlight("x"), Err(TokenizeError::Invalid(actual)) if actual == expected)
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
        highlighter.highlight("x"),
        Err(TokenizeError::Invalid(InvalidOutput::UnsupportedSyntax(
            SyntaxMode::Vscode
        )))
    ));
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
    let output = regular.highlight("abc").unwrap();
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
            .highlight("名")
            .unwrap();
        assert_eq!(output.tokens().mode(), Mode::SyntaxOnly);
        assert_eq!(output.tokens().syntax_mode(), Some(syntax));
        assert!(output.tokens().semantic_tokens().is_empty());
        let combined = Highlighter::with_mode(&mut language, &theme, Mode::Combined)
            .unwrap()
            .highlight("名")
            .unwrap();
        assert_eq!(combined.tokens().semantic_tokens(), [token(0, 3, 0, 1)]);
        assert_eq!(language.analyses.get(), 2);
    }
}
