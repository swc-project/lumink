mod support;

use lumink_core::{Mode, Selector, Style, StyledSpan, Theme, TokenStreams, compose, tokenize};
use support::{Fixture, capture, token};

fn style(name: &str) -> Style {
    let names = [
        "base",
        "class",
        "function.builtin",
        "property",
        "string",
        "type",
        "type.class",
        "type.class.definition",
        "variable",
        "variable.parameter",
        "variable.special",
    ];
    let index = names
        .iter()
        .position(|candidate| *candidate == name)
        .unwrap();
    Style {
        foreground: Some([index as u8, 0, 0, 255]),
        ..Style::default()
    }
}

#[test]
fn overlays_capture_and_semantic_styles_field_by_field() {
    let mut language = Fixture(Some(TokenStreams::Zed {
        captures: vec![
            capture(0, 4, 0),
            capture(0, 3, 1),
            capture(0, 3, 2),
            capture(3, 4, 0),
        ],
        semantic: vec![token(3, 4, 0, 0), token(0, 3, 0, 1)],
    }));
    let document = tokenize(&mut language, "名x", Mode::Combined).unwrap();
    let background = Some([0, 0, 1, 255]);
    let theme = Theme {
        document_style: Style {
            background,
            ..style("base")
        }
        .into(),
        styles: [
            (
                "variable",
                Style {
                    italic: Some(true),
                    ..style("variable")
                }
                .into(),
            ),
            (
                "variable.parameter",
                Style {
                    underline: Some(true),
                    ..style("variable.parameter")
                }
                .into(),
            ),
            (
                "variable.special",
                Style {
                    strikethrough: Some(true),
                    ..style("variable.special")
                }
                .into(),
            ),
        ]
        .into_iter()
        .collect(),
        semantic_rules: vec![(
            Selector::parse("parameter.declaration:test").unwrap(),
            Style {
                underline: Some(false),
                bold: Some(true),
                ..Style::default()
            }
            .into(),
        )],
        ..Theme::default()
    };
    assert_eq!(
        compose(&document, &theme).unwrap(),
        [
            StyledSpan {
                range: 0..3,
                style: Style {
                    background,
                    bold: Some(true),
                    underline: Some(false),
                    strikethrough: Some(true),
                    ..style("variable.parameter")
                },
            },
            StyledSpan {
                range: 3..4,
                style: Style {
                    background,
                    italic: Some(true),
                    underline: Some(true),
                    ..style("variable.parameter")
                },
            },
        ]
    );
}

#[test]
fn an_empty_capture_key_stops_dotted_fallback() {
    let mut language = Fixture(Some(TokenStreams::Zed {
        captures: vec![capture(0, 1, 1), capture(1, 2, 2)],
        semantic: vec![],
    }));
    let document = tokenize(&mut language, "ab", Mode::Combined).unwrap();
    let theme = Theme {
        document_style: style("base").into(),
        styles: [
            ("variable", style("variable").into()),
            ("variable.parameter", Style::default().into()),
        ]
        .into_iter()
        .collect(),
        ..Theme::default()
    };
    assert_eq!(
        compose(&document, &theme).unwrap(),
        [
            StyledSpan {
                range: 0..1,
                style: style("base")
            },
            StyledSpan {
                range: 1..2,
                style: style("variable")
            },
        ]
    );
}

#[test]
fn capture_specificity_precedes_language_and_empty_keys_stop_parent_lookup() {
    let mut theme = Theme {
        document_style: style("base").into(),
        styles: [
            ("variable", style("variable").into()),
            ("variable:test", style("string").into()),
            ("variable.parameter", style("variable.parameter").into()),
            ("variable.special:foreign", Style::default().into()),
        ]
        .into_iter()
        .collect(),
        ..Theme::default()
    };
    let mut language = Fixture(Some(TokenStreams::Zed {
        captures: vec![capture(0, 1, 1), capture(1, 2, 2)],
        semantic: vec![],
    }));
    let document = tokenize(&mut language, "ab", Mode::Combined).unwrap();
    let spans = compose(&document, &theme).unwrap();
    assert_eq!(spans[0].style, style("variable.parameter"));
    assert_eq!(spans[1].style, style("string"));

    theme
        .styles
        .insert("variable.special:test", Style::default().into());
    assert_eq!(compose(&document, &theme).unwrap()[1].style, style("base"));
}

#[test]
fn tries_semantic_fallback_keys_in_their_declared_order() {
    let mut language = Fixture(Some(TokenStreams::Zed {
        captures: Vec::new(),
        semantic: vec![token(0, 1, 1, 0)],
    }));
    let document = tokenize(&mut language, "C", Mode::Combined).unwrap();
    let class = Style {
        bold: Some(true),
        ..style("class")
    };
    let theme = Theme {
        styles: [
            ("class", class.into()),
            (
                "type",
                Style {
                    italic: Some(true),
                    ..style("type")
                }
                .into(),
            ),
        ]
        .into_iter()
        .collect(),
        ..Theme::default()
    };
    assert_eq!(
        compose(&document, &theme).unwrap(),
        [StyledSpan {
            range: 0..1,
            style: class
        }]
    );
}

#[test]
fn missing_or_empty_modifier_styles_preserve_general_styles() {
    for specialized in [None, Some(Style::default())] {
        let mut language = Fixture(Some(TokenStreams::SemanticOnly {
            semantic: vec![token(0, 1, 1, 1)],
        }));
        let document = tokenize(&mut language, "C", Mode::SemanticOnly).unwrap();
        let mut theme = Theme {
            styles: [("type.class", style("type.class").into())]
                .into_iter()
                .collect(),
            ..Theme::default()
        };
        if let Some(specialized) = specialized {
            theme
                .styles
                .insert("type.class.definition", specialized.into());
        }
        assert_eq!(
            compose(&document, &theme).unwrap(),
            [StyledSpan {
                range: 0..1,
                style: style("type.class")
            }]
        );
    }
}

#[test]
fn modifier_styles_overlay_general_styles_field_by_field() {
    let mut language = Fixture(Some(TokenStreams::SemanticOnly {
        semantic: vec![token(0, 1, 1, 1)],
    }));
    let document = tokenize(&mut language, "C", Mode::SemanticOnly).unwrap();
    let background = Some([0, 0, 1, 255]);
    let theme = Theme {
        styles: [
            (
                "type.class",
                Style {
                    bold: Some(true),
                    italic: Some(true),
                    ..style("type.class")
                }
                .into(),
            ),
            (
                "type.class.definition",
                Style {
                    background,
                    bold: Some(false),
                    underline: Some(true),
                    strikethrough: Some(true),
                    ..Style::default()
                }
                .into(),
            ),
        ]
        .into_iter()
        .collect(),
        ..Theme::default()
    };
    assert_eq!(
        compose(&document, &theme).unwrap(),
        [StyledSpan {
            range: 0..1,
            style: Style {
                background,
                bold: Some(false),
                italic: Some(true),
                underline: Some(true),
                strikethrough: Some(true),
                ..style("type.class")
            },
        }]
    );
}

#[test]
fn explicit_rules_override_modifier_defaults_without_erasing_other_fields() {
    let mut language = Fixture(Some(TokenStreams::SemanticOnly {
        semantic: vec![token(0, 1, 1, 1)],
    }));
    let document = tokenize(&mut language, "C", Mode::SemanticOnly).unwrap();
    let theme = Theme {
        styles: [
            ("type.class", style("type.class").into()),
            (
                "type.class.definition",
                Style {
                    underline: Some(true),
                    ..style("type.class.definition")
                }
                .into(),
            ),
        ]
        .into_iter()
        .collect(),
        semantic_rules: vec![(
            Selector::parse("class").unwrap(),
            Style {
                underline: Some(false),
                italic: Some(true),
                ..Style::default()
            }
            .into(),
        )],
        ..Theme::default()
    };
    assert_eq!(
        compose(&document, &theme).unwrap(),
        [StyledSpan {
            range: 0..1,
            style: Style {
                underline: Some(false),
                italic: Some(true),
                ..style("type.class.definition")
            },
        }]
    );
}

#[test]
fn modifier_rules_use_the_first_available_style_without_merging_candidates() {
    let definition = Style {
        foreground: Some([0, 1, 0, 255]),
        ..Style::default()
    };
    let underline = Style {
        underline: Some(true),
        ..Style::default()
    };
    for (specialized, expected) in [
        (None, definition),
        (Some(Style::default()), definition),
        (
            Some(underline),
            Style {
                underline: Some(true),
                ..style("type.class")
            },
        ),
    ] {
        let mut language = Fixture(Some(TokenStreams::SemanticOnly {
            semantic: vec![token(0, 1, 1, 1)],
        }));
        let document = tokenize(&mut language, "C", Mode::SemanticOnly).unwrap();
        let mut theme = Theme {
            styles: [
                ("type.class", style("type.class").into()),
                ("type.definition", definition.into()),
            ]
            .into_iter()
            .collect(),
            ..Theme::default()
        };
        if let Some(specialized) = specialized {
            theme
                .styles
                .insert("type.class.definition", specialized.into());
        }
        assert_eq!(
            compose(&document, &theme).unwrap(),
            [StyledSpan {
                range: 0..1,
                style: expected
            }]
        );
    }
}

#[test]
fn missing_legend_modifiers_do_not_turn_defaults_into_unconditional_rules() {
    use lumink_core::{Language, LanguageMetadata, Legend};
    use std::convert::Infallible;

    struct NoDeclaration;
    impl Language for NoDeclaration {
        type Error = Infallible;

        fn metadata(&self) -> &'static LanguageMetadata {
            &LanguageMetadata {
                language: "no-declaration",
                capture_names: &[],
                legend: Legend {
                    token_types: &["class"],
                    token_modifiers: &["readonly"],
                },
                modes: &[Mode::SemanticOnly],
                semantic_fallbacks: &[],
            }
        }

        fn collect_tokens(&mut self, _: &str, _: Mode) -> Result<TokenStreams, Self::Error> {
            Ok(TokenStreams::SemanticOnly {
                semantic: vec![token(0, 1, 0, 1)],
            })
        }
    }

    let document = tokenize(&mut NoDeclaration, "C", Mode::SemanticOnly).unwrap();
    let theme = Theme {
        styles: [
            ("type.class", style("type.class").into()),
            (
                "type.class.definition",
                style("type.class.definition").into(),
            ),
        ]
        .into_iter()
        .collect(),
        ..Theme::default()
    };
    assert_eq!(
        compose(&document, &theme).unwrap(),
        [StyledSpan {
            range: 0..1,
            style: style("type.class")
        }]
    );
}

#[test]
fn interval_sweep_matches_pointwise_precedence() {
    use std::cmp::Reverse;
    let parameter = Style {
        bold: Some(true),
        ..style("variable.parameter")
    };
    let special = Style {
        italic: Some(true),
        ..style("variable.special")
    };
    let semantic = Style {
        underline: Some(true),
        bold: Some(false),
        ..Style::default()
    };
    let theme = Theme {
        document_style: style("base").into(),
        styles: [
            ("variable.parameter", parameter.into()),
            ("variable.special", special.into()),
        ]
        .into_iter()
        .collect(),
        semantic_rules: vec![(Selector::parse("class").unwrap(), semantic.into())],
        ..Theme::default()
    };
    let intervals: Vec<_> = (0..6)
        .flat_map(|start| ((start + 1)..=6).map(move |end| start..end))
        .collect();
    for a in &intervals {
        for b in &intervals {
            let first = capture(a.start, a.end, 1);
            let second = capture(b.start, b.end, 2);
            let (first, second) = if (a.start, Reverse(a.end)) <= (b.start, Reverse(b.end)) {
                (first, second)
            } else {
                (second, first)
            };
            let mut language = Fixture(Some(TokenStreams::Zed {
                captures: vec![capture(0, 6, 0), first, second],
                semantic: vec![token(1, 4, 1, 0), token(5, 6, 1, 0)],
            }));
            let document = tokenize(&mut language, "abcdef", Mode::Combined).unwrap();
            let spans = compose(&document, &theme).unwrap();
            let mut cursor = 0;
            for span in &spans {
                assert_eq!(span.range.start, cursor);
                assert!(span.range.end > cursor);
                cursor = span.range.end;
            }
            assert_eq!(cursor, 6);
            assert!(spans.windows(2).all(|pair| pair[0].style != pair[1].style));
            for byte in 0..6 {
                let winning = document
                    .captures()
                    .unwrap()
                    .iter()
                    .enumerate()
                    .filter(|(_, capture)| {
                        capture.kind.0 != 0 && capture.range.contains(&(byte as u32))
                    })
                    .max_by_key(|(index, capture)| {
                        (capture.range.start, Reverse(capture.range.end), *index)
                    });
                let mut expected = theme.base_style();
                if let Some((_, capture)) = winning {
                    expected = if capture.kind.0 == 1 {
                        parameter
                    } else {
                        special
                    };
                }
                if (1..4).contains(&byte) || byte == 5 {
                    expected.underline = Some(true);
                    expected.bold = Some(false);
                }
                assert_eq!(
                    spans
                        .iter()
                        .find(|span| span.range.contains(&byte))
                        .unwrap()
                        .style,
                    expected,
                    "a={a:?}, b={b:?}, byte={byte}"
                );
            }
        }
    }
    let mut empty = Fixture(Some(TokenStreams::Zed {
        captures: vec![],
        semantic: vec![],
    }));
    assert!(
        compose(&tokenize(&mut empty, "", Mode::Combined).unwrap(), &theme)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn overlapping_semantic_sweep_matches_pointwise_precedence() {
    use std::cmp::Reverse;

    let parameter = Style {
        bold: Some(true),
        ..style("variable.parameter")
    };
    let class = Style {
        underline: Some(true),
        ..style("type.class")
    };
    let captured = Style {
        italic: Some(true),
        ..style("variable")
    };
    let theme = Theme {
        document_style: style("base").into(),
        styles: [
            ("variable", captured.into()),
            ("variable.parameter", parameter.into()),
            ("type.class", class.into()),
        ]
        .into_iter()
        .collect(),
        ..Theme::default()
    };
    let intervals: Vec<_> = (0..6)
        .flat_map(|start| ((start + 1)..=6).map(move |end| start..end))
        .collect();
    for a in &intervals {
        for b in &intervals {
            for mode in [Mode::Combined, Mode::SemanticOnly] {
                let semantic = vec![
                    token(0, 6, 0, 0),
                    token(a.start, a.end, 1, 0),
                    token(b.start, b.end, 0, 0),
                ];
                let streams = match mode {
                    Mode::SyntaxOnly | Mode::Combined => TokenStreams::Zed {
                        captures: vec![capture(0, 6, 0)],
                        semantic,
                    },
                    Mode::SemanticOnly => TokenStreams::SemanticOnly { semantic },
                };
                let mut language = Fixture(Some(streams));
                let document = tokenize(&mut language, "abcdef", mode).unwrap();
                let spans = compose(&document, &theme).unwrap();
                let mut cursor = 0;
                for span in &spans {
                    assert_eq!(span.range.start, cursor);
                    assert!(span.range.end > cursor);
                    cursor = span.range.end;
                }
                assert_eq!(cursor, 6);
                assert!(spans.windows(2).all(|pair| pair[0].style != pair[1].style));
                for byte in 0..6 {
                    let (_, winner) = document
                        .semantic_tokens()
                        .iter()
                        .enumerate()
                        .filter(|(_, token)| token.range.contains(&(byte as u32)))
                        .max_by_key(|(index, token)| {
                            (token.range.start, Reverse(token.range.end), *index)
                        })
                        .unwrap();
                    let lower = match mode {
                        Mode::SyntaxOnly | Mode::Combined => captured,
                        Mode::SemanticOnly => theme.base_style(),
                    };
                    let overlay = if winner.kind.0 == 0 { parameter } else { class };
                    let expected = Style {
                        foreground: overlay.foreground.or(lower.foreground),
                        bold: overlay.bold.or(lower.bold),
                        underline: overlay.underline.or(lower.underline),
                        ..lower
                    };
                    assert_eq!(
                        spans
                            .iter()
                            .find(|span| span.range.contains(&byte))
                            .unwrap()
                            .style,
                        expected,
                        "a={a:?}, b={b:?}, mode={mode:?}, byte={byte}"
                    );
                }
            }
        }
    }
}

#[test]
fn composes_complete_recorded_python_and_graphql_overlap_responses() {
    use std::convert::Infallible;

    use lumink_core::{Language, LanguageMetadata, Legend, SemanticToken};

    struct Recorded(Vec<SemanticToken>);

    impl Language for Recorded {
        type Error = Infallible;

        fn metadata(&self) -> &'static LanguageMetadata {
            &LanguageMetadata {
                language: "recorded-overlap",
                capture_names: &[],
                legend: Legend {
                    token_types: &["variable", "property", "function", "keyword"],
                    token_modifiers: &["defaultLibrary"],
                },
                modes: &[Mode::Combined, Mode::SemanticOnly],
                semantic_fallbacks: &[],
            }
        }

        fn collect_tokens(&mut self, _: &str, mode: Mode) -> Result<TokenStreams, Self::Error> {
            let semantic = std::mem::take(&mut self.0);
            Ok(match mode {
                Mode::SyntaxOnly | Mode::Combined => TokenStreams::Zed {
                    captures: vec![],
                    semantic,
                },
                Mode::SemanticOnly => TokenStreams::SemanticOnly { semantic },
            })
        }
    }

    // Actual Pyrefly 1.4.1 and Graphox 1.4.1 full responses with
    // overlappingTokenSupport=false, decoded by the servers' own legends.
    // The GraphQL workspace schema is `type Query { productById: String }`.
    let cases = [
        (
            "with open(\"x\") as (left, right):\n    print(left, right)\n",
            vec![
                token(5, 9, 2, 1),
                token(18, 31, 0, 0),
                token(19, 23, 0, 0),
                token(25, 30, 0, 0),
                token(37, 42, 2, 1),
                token(43, 47, 0, 0),
                token(49, 54, 0, 0),
            ],
            18..31,
        ),
        (
            "query { productById }\n",
            vec![token(0, 5, 3, 0), token(8, 19, 1, 0), token(8, 19, 0, 0)],
            8..19,
        ),
    ];
    let theme = Theme {
        document_style: style("base").into(),
        styles: [
            ("variable", style("variable").into()),
            ("property", style("property").into()),
            ("function.builtin", style("function.builtin").into()),
        ]
        .into_iter()
        .collect(),
        ..Theme::default()
    };
    for (source, semantic, witness) in cases {
        for mode in [Mode::Combined, Mode::SemanticOnly] {
            let document = tokenize(&mut Recorded(semantic.clone()), source, mode).unwrap();
            assert_eq!(document.semantic_tokens(), semantic);
            assert!(compose(&document, &theme).unwrap().contains(&StyledSpan {
                range: witness.clone(),
                style: style("variable"),
            }));
        }
    }
}
