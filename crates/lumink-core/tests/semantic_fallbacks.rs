use std::convert::Infallible;

use lumink_core::{
    ColorPatch, Language, LanguageMetadata, Legend, Mode, Selector, SemanticFallback,
    SemanticToken, Style, StylePatch, Theme, TokenStreams, TokenTypeId, compose, tokenize,
};

const DEFAULTS: &[SemanticFallback] = &[
    // The Rust server's extension type and modifier remain intact in the stream.
    SemanticFallback::new(Some("builtinType"), &[], &["type.builtin", "type"]),
    SemanticFallback::new(None, &["mutable"], &["markup.underline"]),
    SemanticFallback::new(Some("variable"), &["absent"], &["string"]),
    SemanticFallback::new(Some("absent"), &[], &["string"]),
];
static FIRST: LanguageMetadata = LanguageMetadata::new(
    "native",
    &[],
    Legend {
        token_types: &["variable", "builtinType"],
        token_modifiers: &["mutable", "declaration"],
    },
    &[Mode::Combined, Mode::SemanticOnly],
)
.with_semantic_fallbacks(DEFAULTS);
static REORDERED: LanguageMetadata = LanguageMetadata::new(
    "native",
    &[],
    Legend {
        token_types: &["builtinType", "variable"],
        token_modifiers: &["declaration", "mutable"],
    },
    &[Mode::Combined, Mode::SemanticOnly],
)
.with_semantic_fallbacks(DEFAULTS);
static OTHER: LanguageMetadata = LanguageMetadata::new(
    "other",
    &[],
    Legend {
        token_types: FIRST.legend.token_types,
        token_modifiers: FIRST.legend.token_modifiers,
    },
    FIRST.modes,
);

struct Names(&'static LanguageMetadata);

impl Language for Names {
    type Error = Infallible;

    fn metadata(&self) -> &'static LanguageMetadata {
        self.0
    }

    fn collect_tokens(&mut self, _: &str, mode: Mode) -> Result<TokenStreams, Self::Error> {
        let legend = &self.0.legend;
        let kind =
            |name| TokenTypeId(legend.token_types.iter().position(|&s| s == name).unwrap() as u32);
        let mutable = 1
            << legend
                .token_modifiers
                .iter()
                .position(|&s| s == "mutable")
                .unwrap();
        let semantic = vec![
            SemanticToken {
                range: (0..5).into(),
                kind: kind("builtinType"),
                modifiers: 0,
            },
            SemanticToken {
                range: (6..11).into(),
                kind: kind("variable"),
                modifiers: mutable,
            },
            SemanticToken {
                range: (12..17).into(),
                kind: kind("variable"),
                modifiers: 0,
            },
        ];
        Ok(match mode {
            Mode::SyntaxOnly | Mode::Combined => TokenStreams::Zed {
                captures: vec![],
                semantic,
            },
            Mode::SemanticOnly => TokenStreams::SemanticOnly { semantic },
        })
    }
}

fn style(color: u8) -> Style {
    Style {
        foreground: Some([color, 0, 0, 255]),
        ..Style::default()
    }
}

#[test]
fn language_defaults_bind_by_name_without_changing_portable_themes_or_tokens() {
    let theme = Theme {
        document_style: style(1).into(),
        styles: [
            ("type", style(2).into()),
            ("variable", style(3).into()),
            ("string", style(4).into()),
            (
                "markup.underline",
                Style {
                    underline: Some(true),
                    ..Style::default()
                }
                .into(),
            ),
        ]
        .into_iter()
        .collect(),
        ..Theme::default()
    };
    let bytes = theme.encode().unwrap();
    let loaded = Theme::from_bytes(&bytes).unwrap();
    for metadata in [&FIRST, &REORDERED, &OTHER] {
        for &mode in metadata.modes {
            let document = tokenize(&mut Names(metadata), "usize count plain", mode).unwrap();
            let raw = document.semantic_tokens().to_vec();
            let direct = compose(&document, &theme).unwrap();
            assert_eq!(loaded.prepare(metadata).compose(&document).unwrap(), direct);
            assert_eq!(document.semantic_tokens(), raw);
            let at = |byte| {
                direct
                    .iter()
                    .find(|span| span.range.contains(&byte))
                    .unwrap()
                    .style
            };
            if metadata.language == "native" {
                assert_eq!(at(0), style(2));
                assert_eq!(
                    at(6),
                    Style {
                        underline: Some(true),
                        ..style(3)
                    }
                );
            } else {
                assert_eq!(at(0), style(1));
                assert_eq!(at(6), style(3));
            }
            assert_eq!(at(12), style(3));
        }
    }
    assert_eq!(loaded.encode().unwrap(), bytes);
    let mut no_underline = theme;
    no_underline.styles.remove("markup.underline");
    let document = tokenize(&mut Names(&FIRST), "usize count plain", Mode::SemanticOnly).unwrap();
    assert_eq!(
        compose(&document, &no_underline).unwrap()[2].style,
        style(3)
    );
}

#[test]
fn language_defaults_use_selector_specificity_then_source_order() {
    static METADATA: LanguageMetadata = LanguageMetadata::new(
        "native",
        &[],
        Legend {
            token_types: FIRST.legend.token_types,
            token_modifiers: FIRST.legend.token_modifiers,
        },
        FIRST.modes,
    )
    .with_semantic_fallbacks(&[
        SemanticFallback::new(Some("variable"), &["mutable"], &["variable.special"]),
        SemanticFallback::new(Some("variable"), &["mutable"], &["constant"]),
        SemanticFallback::new(Some("variable"), &[], &["variable"]),
    ]);
    let theme = Theme {
        styles: [
            ("variable", style(1).into()),
            ("variable.special", style(2).into()),
            ("constant", style(3).into()),
        ]
        .into_iter()
        .collect(),
        ..Theme::default()
    };
    let document = tokenize(
        &mut Names(&METADATA),
        "usize count plain",
        Mode::SemanticOnly,
    )
    .unwrap();
    let spans = compose(&document, &theme).unwrap();
    let at = |byte| {
        spans
            .iter()
            .find(|span| span.range.contains(&byte))
            .unwrap()
            .style
    };
    assert_eq!(at(6), style(3));
    assert_eq!(at(12), style(1));
}

#[test]
fn explicit_rules_override_language_defaults_field_by_field() {
    let mut theme = Theme {
        document_style: style(1).into(),
        styles: [
            ("type", style(2).into()),
            ("variable", style(3).into()),
            (
                "markup.underline",
                Style {
                    underline: Some(true),
                    ..Style::default()
                }
                .into(),
            ),
        ]
        .into_iter()
        .collect(),
        semantic_rules: vec![(
            Selector::parse("*").unwrap(),
            Style {
                underline: Some(false),
                ..Style::default()
            }
            .into(),
        )],
        ..Theme::default()
    };
    for metadata in [&FIRST, &REORDERED] {
        let document = tokenize(&mut Names(metadata), "usize count plain", Mode::Combined).unwrap();
        let spans = compose(&document, &theme).unwrap();
        assert_eq!(
            spans
                .iter()
                .find(|span| span.range.contains(&6))
                .unwrap()
                .style,
            Style {
                underline: Some(false),
                ..style(3)
            }
        );
    }
    // A default's reset remains a reset through the portable binding path.
    theme.styles.insert(
        "type.builtin",
        StylePatch {
            foreground: ColorPatch::Document,
            ..StylePatch::default()
        },
    );
    let document = tokenize(&mut Names(&FIRST), "usize count plain", Mode::SemanticOnly).unwrap();
    assert_eq!(
        theme.prepare(&FIRST).compose(&document).unwrap()[0]
            .style
            .foreground,
        Some([1, 0, 0, 255])
    );
}

#[test]
fn witnessed_standard_lexical_tokens_use_the_pinned_zed_styles() {
    static METADATA: LanguageMetadata = LanguageMetadata::new(
        "lexical",
        &[],
        Legend {
            token_types: &[
                "string",
                "number",
                "operator",
                "keyword",
                "struct",
                "macro",
                "comment",
                "decorator",
                "enum",
                "interface",
                "typeParameter",
            ],
            token_modifiers: &["declaration", "documentation"],
        },
        &[Mode::SemanticOnly],
    );
    struct Lexical;
    impl Language for Lexical {
        type Error = Infallible;
        fn metadata(&self) -> &'static LanguageMetadata {
            &METADATA
        }
        fn collect_tokens(&mut self, _: &str, _: Mode) -> Result<TokenStreams, Self::Error> {
            Ok(TokenStreams::SemanticOnly {
                semantic: (0..11)
                    .map(|kind| SemanticToken {
                        range: (kind..kind + 1).into(),
                        kind: TokenTypeId(kind),
                        modifiers: match kind {
                            4 | 8 | 9 | 10 => 1,
                            6 => 2,
                            _ => 0,
                        },
                    })
                    .collect(),
            })
        }
    }
    let roles = [
        "string",
        "number",
        "operator",
        "keyword",
        "type.struct.definition",
        "function.macro",
        "comment.documentation",
        "attribute",
        "type.enum.definition",
        "type.interface.definition",
        "type.parameter.definition",
    ];
    let theme = Theme {
        styles: roles
            .iter()
            .enumerate()
            .map(|(i, &name)| (name, style(i as u8 + 1).into()))
            .collect(),
        ..Theme::default()
    };
    let document = tokenize(&mut Lexical, "abcdefghijk", Mode::SemanticOnly).unwrap();
    let spans = compose(&document, &theme).unwrap();
    assert_eq!(spans.len(), roles.len());
    for (index, span) in spans.iter().enumerate() {
        assert_eq!(span.style, style(index as u8 + 1));
    }
}
