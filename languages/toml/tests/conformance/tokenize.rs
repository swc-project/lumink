use lumink_core::{
    ByteRange, Language, Mode, SyntaxMode, TokenStreams, tokenize, tokenize_with_syntax,
};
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
    assert_eq!(string.range, (12..18).into());
    assert_eq!(
        &source[string.range.start as usize..string.range.end as usize],
        "\"😀\""
    );
}

#[test]
fn syntax_errors_do_not_discard_later_trustworthy_tokens() {
    let source = include_str!("../inputs/legacy-recovery.toml");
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

fn assert_unchanged_highlighting(complete: &str, broken: &str, fragment: &str) {
    let highlight = |source: &str| {
        let zed = tokenize(&mut Toml, source, Mode::Combined).unwrap();
        let vscode =
            tokenize_with_syntax(&mut Toml, source, Mode::Combined, SyntaxMode::Vscode).unwrap();
        assert_eq!(zed.semantic_tokens(), vscode.semantic_tokens());

        let start = source.find(fragment).unwrap();
        let within = |range: ByteRange| {
            let offset = |byte: u32| (byte as usize).saturating_sub(start).min(fragment.len());
            offset(range.start)..offset(range.end)
        };
        let mut captures = vec![None; fragment.len()];
        let mut roles = vec![None; fragment.len()];
        let mut scopes = vec![Vec::new(); fragment.len()];
        for capture in zed.captures().unwrap() {
            captures[within(capture.range)].fill(Some(capture.kind));
        }
        for token in zed.semantic_tokens() {
            roles[within(token.range)].fill(Some(token.kind));
        }
        for (range, stack) in vscode.vscode_syntax().unwrap().runs() {
            scopes[within(range)].fill(stack.to_vec());
        }
        (captures, roles, scopes)
    };
    assert_eq!(highlight(broken), highlight(complete), "{broken}");
}

#[test]
fn unmatched_delimiters_preserve_enclosing_scopes() {
    assert_unchanged_highlighting(
        "xs = [1, 2, { x = ['名'] }]",
        "xs = [1, }, 2, { x = ['名'",
        "2, { x = ['名'",
    );
}

#[test]
fn malformed_lines_do_not_change_later_entries() {
    let valid = "answer = 42\n[good]\nretained = true\n";
    for prefix in [
        "[broken\n",
        "[[unfinished]\n",
        "missing =\n",
        "when = 2026-\n",
    ] {
        assert_unchanged_highlighting(valid, &format!("{prefix}{valid}"), valid);
    }
}

#[test]
fn only_table_headers_use_brackets_as_operators() {
    let source = "[[items]]\nvalues = [[0]]\n";
    let document =
        tokenize_with_syntax(&mut Toml, source, Mode::Combined, SyntaxMode::Vscode).unwrap();
    let header_brackets: Vec<_> = document
        .vscode_syntax()
        .unwrap()
        .runs()
        .filter(|(_, scopes)| scopes.leaf() == Some("punctuation.definition.array.table.toml"))
        .map(|(range, _)| range)
        .collect();
    let bracket_operators: Vec<_> = document
        .semantic_tokens()
        .iter()
        .filter(|t| Toml.metadata().legend.token_types[t.kind.0 as usize] == "operator")
        .filter(|t| matches!(source.as_bytes()[t.range.start as usize], b'[' | b']'))
        .map(|t| t.range)
        .collect();
    assert!(!header_brackets.is_empty());
    assert_eq!(header_brackets, bracket_operators);
}
