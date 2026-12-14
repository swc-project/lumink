use lumink_core::{Language, Mode, TokenStreams, tokenize};
use lumink_language_toml::Toml;

#[test]
fn both_modes_validate_empty_unicode_and_recoverable_input() {
    for source in [
        "",
        "# 🙂\r\n\"名\" = \"😀\"\r\n",
        include_str!("../inputs/legacy-recovery.toml"),
    ] {
        let combined = tokenize(&mut Toml, source, Mode::Combined).unwrap();
        let semantic_only = tokenize(&mut Toml, source, Mode::SemanticOnly).unwrap();
        assert_eq!(combined.source(), source);
        assert_eq!(combined.semantic_tokens(), semantic_only.semantic_tokens());
        assert!(combined.captures().is_some());
        assert!(semantic_only.captures().is_none());
        let reconstructed: String = lumink_core::compose(&combined, &lumink_core::Theme::default())
            .unwrap()
            .iter()
            .map(|span| &source[span.range.clone()])
            .collect();
        assert_eq!(reconstructed, source);
    }
}

#[test]
fn quoted_and_table_keys_use_protocol_roles_instead_of_value_spellings() {
    let source = "true = [1]\n\"quoted\" = {}\n[false.table]\nanswer = true\n";
    let TokenStreams::Zed { semantic, .. } = Toml.collect_tokens(source, Mode::Combined).unwrap()
    else {
        unreachable!()
    };
    let actual: Vec<_> = semantic
        .iter()
        .filter_map(|token| {
            let kind = Toml.metadata().legend.token_types[token.kind.0 as usize];
            matches!(kind, "key" | "table" | "boolean").then(|| {
                (
                    &source[token.range.start as usize..token.range.end as usize],
                    kind,
                )
            })
        })
        .collect();
    assert_eq!(
        actual,
        [
            ("true", "key"),
            ("\"quoted\"", "key"),
            ("false", "table"),
            ("table", "table"),
            ("answer", "key"),
            ("true", "boolean")
        ]
    );
}

#[test]
fn unicode_byte_ranges_and_source_order_are_ready_before_normalization() {
    let source = "\"名🙂\" = \"😀\"\r\n[[table]]\r\n";
    let TokenStreams::SemanticOnly { semantic } =
        Toml.collect_tokens(source, Mode::SemanticOnly).unwrap()
    else {
        unreachable!()
    };
    assert!(
        semantic
            .windows(2)
            .all(|adjacent| adjacent[0].range.end <= adjacent[1].range.start)
    );
    let string = semantic
        .iter()
        .find(|token| Toml.metadata().legend.token_types[token.kind.0 as usize] == "string")
        .unwrap();
    assert_eq!(string.range, 12..18);
    assert_eq!(
        &source[string.range.start as usize..string.range.end as usize],
        "\"😀\""
    );
}

#[test]
fn syntax_errors_do_not_discard_later_trustworthy_tokens() {
    let source = include_str!("../inputs/legacy-recovery.toml");
    assert!(!taplo::parser::parse(source).errors.is_empty());
    let document = tokenize(&mut Toml, source, Mode::Combined).unwrap();
    for expected in ["# retained after errors", "retained", "\"after\""] {
        assert!(document.semantic_tokens().iter().any(|token| &source
            [token.range.start as usize..token.range.end as usize]
            == expected));
    }
}

#[test]
fn only_the_first_detached_schema_comment_receives_a_keyword() {
    for (source, keywords) in [
        ("#:schema ./first.json", 1),
        ("#:schema ./first.json\n#:schema ./second.json\n", 1),
        ("#:schema ./attached.json\nkey = true\n", 0),
        ("# detached\n\n#:schema ./attached.json\nkey = true\n", 0),
        (
            "#:schema ./first.json\n\n#:schema ./attached.json\nkey = true\n",
            1,
        ),
        (
            "# ordinary\r\n# :schema ./first.json\r\n \t\r\nkey = true\r\n",
            1,
        ),
        ("#:schema ./first.json\n\n=\nkey = true\n", 1),
    ] {
        let document = tokenize(&mut Toml, source, Mode::SemanticOnly).unwrap();
        let actual: Vec<_> = document
            .semantic_tokens()
            .iter()
            .filter(|token| Toml.metadata().legend.token_types[token.kind.0 as usize] == "keyword")
            .map(|token| &source[token.range.start as usize..token.range.end as usize])
            .collect();
        assert_eq!(actual, vec![":schema"; keywords], "{source:?}");
    }
}
