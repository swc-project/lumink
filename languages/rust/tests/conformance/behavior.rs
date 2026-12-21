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

#[test]
fn syntax_only_preserves_nested_names_and_macro_punctuation() {
    let source = r#"#[outer::check(test(foo))]
macro_rules! m { ($e /* gap */ :expr) => { a::b : : c } }
fn f(S { ref key, other: value }: S) {
    let _ = S { key, other: make::<Vec<u8>>(value) };
    let _ = a.0.1;
}"#;
    let doc = tokenize(&mut Rust, source, Mode::SyntaxOnly).unwrap();
    let roles = |name: &str| {
        doc.captures()
            .unwrap()
            .iter()
            .filter_map(|capture| {
                let range = capture.range;
                (&source[range.start as usize..range.end as usize] == name)
                    .then(|| doc.metadata().capture_names[capture.kind.0 as usize])
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(roles("outer"), ["variable"]);
    assert_eq!(roles("check"), ["attribute"]);
    assert_eq!(roles("expr"), ["type"]);
    assert_eq!(roles("::"), ["punctuation.delimiter"; 2]);
    assert_eq!(
        roles(":"),
        [
            "operator",
            "punctuation.delimiter",
            "punctuation.delimiter",
            "operator",
            "operator",
            "operator",
            "operator",
            "operator",
        ]
    );
    assert_eq!(roles("key"), ["property"; 2]);
    assert_eq!(roles("value"), ["variable.parameter", "variable"]);
    assert_eq!(roles("make"), ["function"]);
    assert_eq!(roles("."), ["punctuation.delimiter"; 2]);
    assert_eq!(roles("0"), ["number"]);
    assert_eq!(roles("1"), ["number"]);
}

#[test]
fn syntax_only_uses_the_literal_specific_escape_rules() {
    let source = r##"fn 名() { let _ = ("é\n", b"\xF0", c"\xFF", r#"\n"#, br"\t", cr#"\n"#, b'\t', '\u{1F980}'); }"##;
    let doc = tokenize(&mut Rust, source, Mode::SyntaxOnly).unwrap();
    let escapes: Vec<_> = doc
        .captures()
        .unwrap()
        .iter()
        .filter(|c| doc.metadata().capture_names[c.kind.0 as usize] == "string.escape")
        .map(|c| &source[c.range.start as usize..c.range.end as usize])
        .collect();
    assert_eq!(escapes, [r"\n", r"\xF0", r"\xFF", r"\t", r"\u{1F980}"]);
}

#[test]
fn preserves_following_items_after_local_errors() {
    for broken in [
        r#"fn bad() { let _ = c"\q"; }"#,
        "fn bad() { let x = ; }",
        "fn bad() { call(1, ; }",
        "fn bad() { 名. ; }",
        "fn bad() { let _ = S { a: , b: 1 }; }",
        "fn bad() { m!([a, b]); let = ; }",
    ] {
        let source = format!("{broken}\r\nfn after() {{}}");
        let start = source.find("after").unwrap() as u32;
        for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
            for mode in [Mode::SyntaxOnly, Mode::Combined] {
                let doc = tokenize_with_syntax(&mut Rust, &source, mode, syntax).unwrap();
                if let Some(captures) = doc.captures() {
                    assert!(captures.iter().any(|c| c.range == (start..start + 5).into()
                        && doc.metadata().capture_names[c.kind.0 as usize]
                            == "function.definition"));
                }
                if let Some(scopes) = doc.vscode_syntax() {
                    assert!(scopes.runs().any(|(range, stack)| {
                        range == (start..start + 5).into()
                            && stack.iter_rev().any(|s| s == "entity.name.function.rust")
                            && stack
                                .iter_rev()
                                .any(|s| s == "meta.function.definition.rust")
                            && !stack.iter_rev().any(|s| s == "meta.function.call.rust")
                    }));
                }
                if mode == Mode::Combined {
                    assert_eq!(
                        semantic_names(&doc, "after"),
                        [("function", vec!["declaration"])],
                        "{broken}"
                    );
                }
            }
        }
    }
}

#[test]
fn vscode_uses_parser_boundaries_for_names_dots_and_generic_calls() {
    let source = "//! 文档\nfn 名称(参数: u8) { let café = Type::<T>::new::<Vec<(T, T)>>((参数, 参数), café); let n = 2.; 0.into(); }";
    for mode in [Mode::SyntaxOnly, Mode::Combined] {
        let doc = tokenize_with_syntax(&mut Rust, source, mode, SyntaxMode::Vscode).unwrap();
        let scopes_at = |text: &str, relative| {
            let index = source.find(text).unwrap() as u32 + relative;
            doc.vscode_syntax()
                .unwrap()
                .runs()
                .find(|(range, _)| range.start <= index && index < range.end)
                .unwrap()
                .1
                .to_vec()
        };
        assert!(scopes_at("//!", 0).contains(&"comment.line.documentation.rust"));
        assert!(scopes_at("名称", 0).contains(&"entity.name.function.rust"));
        assert!(scopes_at("café", 0).contains(&"variable.other.rust"));
        assert!(!scopes_at("Type", 0).contains(&"meta.function.call.rust"));
        assert!(scopes_at("new", 0).contains(&"meta.function.call.rust"));
        assert!(scopes_at("café)", 0).contains(&"meta.function.call.rust"));
        assert!(!scopes_at("let n", 0).contains(&"meta.function.call.rust"));
        assert!(scopes_at("2.", 1).contains(&"punctuation.separator.dot.decimal.rust"));
        assert!(scopes_at("0.", 1).contains(&"keyword.operator.access.dot.rust"));
    }
}

#[test]
fn block_arguments_keep_local_syntax_and_the_enclosing_call() {
    let source =
        "fn f() { run(|| { use core::str::FromStr; let t: fn(*const Value) = g; t(ptr) }); }";
    let doc =
        tokenize_with_syntax(&mut Rust, source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap();
    let scopes = |text: &str| {
        let start = source.find(text).unwrap() as u32;
        doc.vscode_syntax()
            .unwrap()
            .runs()
            .find(|(range, _)| range.start == start)
            .unwrap()
            .1
            .to_vec()
    };
    assert!(scopes("use").contains(&"meta.use.rust"));
    assert!(scopes("str::").contains(&"entity.name.namespace.rust"));
    assert!(scopes("fn(*").contains(&"keyword.other.fn.rust"));
    assert!(scopes("const").contains(&"storage.modifier.rust"));
    assert!(scopes("Value").contains(&"entity.name.type.rust"));
    assert_eq!(
        scopes("ptr")
            .iter()
            .filter(|&&s| s == "meta.function.call.rust")
            .count(),
        2
    );
}
