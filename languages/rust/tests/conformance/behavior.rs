use lumink_core::{
    Mode, Selector, Style, SyntaxMode, Theme, TokenizedDocument, compose, tokenize,
    tokenize_with_syntax,
};
use lumink_language_rust::{Rust, RustSession};

use lumink_test_support::palette;

const REFERENCE: &str = "pub mod math { pub fn double(value: i32) -> i32 { value * 2 } }\npub fn apply(mut total: i32) -> i32 { let transform = math::double; total = transform(total); total }\n";

fn semantic_names(
    document: &TokenizedDocument<'_>,
    name: &str,
) -> Vec<(&'static str, Vec<&'static str>)> {
    let legend = &document.metadata().legend;
    document
        .semantic_tokens()
        .iter()
        .filter(|token| {
            &document.source()[token.range.start as usize..token.range.end as usize] == name
        })
        .map(|token| {
            let modifiers = legend
                .token_modifiers
                .iter()
                .enumerate()
                .filter_map(|(index, name)| (token.modifiers & (1 << index) != 0).then_some(*name))
                .collect();
            (legend.token_types[token.kind.0 as usize], modifiers)
        })
        .collect()
}

fn byte_styles(document: &TokenizedDocument<'_>, theme: &Theme<'_>) -> Vec<Style> {
    compose(document, theme)
        .unwrap()
        .into_iter()
        .flat_map(|span| std::iter::repeat_n(span.style, span.range.len()))
        .collect()
}

#[test]
fn keeps_function_references_distinct_from_callable_variables() {
    let document = tokenize(&mut Rust, REFERENCE, Mode::Combined).unwrap();
    assert_eq!(
        semantic_names(&document, "double"),
        [
            ("function", vec!["declaration", "public"]),
            ("function", vec!["public"]),
        ]
    );
    assert_eq!(
        semantic_names(&document, "transform"),
        [
            ("variable", vec!["declaration", "callable"]),
            ("variable", vec!["callable"]),
        ]
    );
    assert_eq!(
        semantic_names(&document, "total"),
        [
            ("parameter", vec!["declaration", "mutable"]),
            ("parameter", vec!["mutable"]),
            ("parameter", vec!["consuming", "mutable"]),
            ("parameter", vec!["mutable"]),
        ]
    );
}

#[test]
fn keeps_the_semantic_stream_equal_with_and_without_syntax() {
    let combined = tokenize(&mut Rust, REFERENCE, Mode::Combined).unwrap();
    let semantic_only = tokenize(&mut Rust, REFERENCE, Mode::SemanticOnly).unwrap();
    assert!(!combined.captures().unwrap().is_empty());
    assert!(semantic_only.captures().is_none());
    assert_eq!(combined.semantic_tokens(), semantic_only.semantic_tokens());
    assert!(combined.captures().unwrap().iter().any(|capture| &REFERENCE
        [capture.range.start as usize..capture.range.end as usize]
        == "pub"));
    assert!(
        !combined
            .semantic_tokens()
            .iter()
            .any(|token| &REFERENCE[token.range.start as usize..token.range.end as usize] == "pub")
    );
}

#[test]
fn session_replaces_the_file_and_matches_fresh_analysis_across_edits() {
    let mut session = RustSession::default();
    let sources = [
        REFERENCE,
        "#[cfg(test)] fn double(x: u32) -> u32 { x * 2 }\nfn f() { double(1); }",
        "fn f() { double(1); }",
        "fn f() { let double = 1; double",
        "",
        "/// 😀\r\nfn 名称(mut 值: i32) { 值 += 1; }\r\n",
        REFERENCE,
    ];
    for (mode, syntax) in [
        (Mode::Combined, SyntaxMode::Zed),
        (Mode::Combined, SyntaxMode::Vscode),
        (Mode::SemanticOnly, SyntaxMode::Zed),
    ] {
        for source in sources {
            let expected = tokenize_with_syntax(&mut Rust, source, mode, syntax).unwrap();
            let actual = tokenize_with_syntax(&mut session, source, mode, syntax).unwrap();
            assert!(std::ptr::eq(actual.metadata(), expected.metadata()));
            assert_eq!(actual.semantic_tokens(), expected.semantic_tokens());
            assert_eq!(actual.captures(), expected.captures());
            if let Some(scopes) = expected.vscode_syntax() {
                assert!(actual.vscode_syntax().unwrap().runs().eq(scopes.runs()));
            }
        }
        session.reset();
    }
}

#[test]
fn themes_can_underline_mutable_tokens_without_changing_their_colors() {
    for mode in [Mode::Combined, Mode::SemanticOnly] {
        let document = tokenize(&mut Rust, REFERENCE, mode).unwrap();
        let mut theme = Theme {
            document_style: palette::style("base").into(),
            styles: palette::SYNTAX_KEYS
                .iter()
                .map(|name| (*name, palette::style(name).into()))
                .collect(),
            ..Theme::default()
        };
        let original = byte_styles(&document, &theme);
        let mutable_bit = 1
            << document
                .metadata()
                .legend
                .token_modifiers
                .iter()
                .position(|name| *name == "mutable")
                .unwrap();
        let mut mutable = vec![false; REFERENCE.len()];
        for token in document
            .semantic_tokens()
            .iter()
            .filter(|token| token.modifiers & mutable_bit != 0)
        {
            mutable[token.range.start as usize..token.range.end as usize].fill(true);
        }
        assert!(mutable.iter().any(|value| *value));
        theme.semantic_rules.push((
            Selector::parse("*.mutable:rust").unwrap(),
            Style {
                underline: Some(true),
                ..Style::default()
            }
            .into(),
        ));
        let expected: Vec<_> = original
            .iter()
            .zip(&mutable)
            .map(|(style, mutable)| Style {
                underline: if *mutable {
                    Some(true)
                } else {
                    style.underline
                },
                ..*style
            })
            .collect();
        assert_eq!(byte_styles(&document, &theme), expected, "{mode:?}");

        theme.semantic_rules.push((
            Selector::parse("*.mutable:rust").unwrap(),
            Style {
                underline: Some(false),
                ..Style::default()
            }
            .into(),
        ));
        let expected: Vec<_> = original
            .iter()
            .zip(&mutable)
            .map(|(style, mutable)| Style {
                underline: if *mutable {
                    Some(false)
                } else {
                    style.underline
                },
                ..*style
            })
            .collect();
        assert_eq!(byte_styles(&document, &theme), expected, "{mode:?}");
    }
}

#[test]
fn keeps_shadowed_immutable_bindings_out_of_mutable_rules() {
    let source = "fn f(mut value: i32) { value += 1; { let value = 2; consume(value); } value; }";
    let document = tokenize(&mut Rust, source, Mode::Combined).unwrap();
    let value = semantic_names(&document, "value");
    assert_eq!(
        value
            .iter()
            .map(|(_, mods)| mods.contains(&"mutable"))
            .collect::<Vec<_>>(),
        [true, true, false, false, true]
    );
    assert_eq!(
        value.iter().map(|(kind, _)| *kind).collect::<Vec<_>>(),
        [
            "parameter",
            "parameter",
            "variable",
            "variable",
            "parameter"
        ]
    );
}

#[test]
fn preserves_unicode_bytes_and_omits_crlf_from_documentation_tokens() {
    let source = "/// 😀 documentation\r\npub fn 名称(mut 值: i32) { let copy = 值; }\r\n";
    for mode in [Mode::Combined, Mode::SemanticOnly] {
        let document = tokenize(&mut Rust, source, mode).unwrap();
        let name_start = source.find("名称").unwrap() as u32;
        let function = document
            .semantic_tokens()
            .iter()
            .find(|token| token.range.start == name_start)
            .unwrap();
        assert_eq!(
            function.range,
            (name_start..name_start + "名称".len() as u32).into()
        );
        let comment = document
            .semantic_tokens()
            .iter()
            .find(|token| {
                document.metadata().legend.token_types[token.kind.0 as usize] == "comment"
            })
            .unwrap();
        assert_eq!(
            &source[comment.range.start as usize..comment.range.end as usize],
            "/// 😀 documentation"
        );
        assert!(document.semantic_tokens().iter().all(|token| {
            !source[token.range.start as usize..token.range.end as usize].contains(['\r', '\n'])
        }));
    }
}

#[test]
fn resolves_raw_names_and_record_fields_in_their_native_roles() {
    let source = "struct Record { r#type: i32 } fn f(r#value: Record) { let Record { r#type } = value; r#type; value.r#type; }";
    let document = tokenize(&mut Rust, source, Mode::Combined).unwrap();
    assert_eq!(
        semantic_names(&document, "r#type")
            .iter()
            .map(|(kind, _)| *kind)
            .collect::<Vec<_>>(),
        ["property", "property", "variable", "property"]
    );
    assert_eq!(
        semantic_names(&document, "value")
            .iter()
            .map(|(kind, _)| *kind)
            .collect::<Vec<_>>(),
        ["parameter", "parameter"]
    );
}

#[test]
fn leaves_external_prelude_names_unresolved_without_a_sysroot() {
    let source = "fn f(_: Vec<Option<u8>>) { println!(\"hello\"); }";
    let document = tokenize(&mut Rust, source, Mode::Combined).unwrap();
    for name in ["Vec", "Option", "println"] {
        assert_eq!(
            semantic_names(&document, name),
            [("unresolvedReference", vec![])]
        );
    }
    assert_eq!(semantic_names(&document, "u8"), [("builtinType", vec![])]);
}

#[test]
fn captures_valid_escapes_inside_nonraw_literals() {
    let source = r##"fn f() { let _ = ("é\n", r"\n", '\n', b'\x41', "\q"); }"##;
    let document = tokenize(&mut Rust, source, Mode::Combined).unwrap();
    let escapes: Vec<_> = document
        .captures()
        .unwrap()
        .iter()
        .filter(|capture| {
            document.metadata().capture_names[capture.kind.0 as usize] == "string.escape"
        })
        .map(|capture| &source[capture.range.start as usize..capture.range.end as usize])
        .collect();
    assert_eq!(escapes, ["\\n", "\\n", "\\x41"]);
    assert_eq!(
        semantic_names(&document, "\\q"),
        [("invalidEscapeSequence", vec![])]
    );
}

#[test]
fn returns_empty_streams_for_empty_input() {
    for mode in [Mode::Combined, Mode::SemanticOnly] {
        let document = tokenize(&mut Rust, "", mode).unwrap();
        assert!(document.semantic_tokens().is_empty());
        assert!(
            document
                .captures()
                .is_none_or(|captures| captures.is_empty())
        );
    }
}
