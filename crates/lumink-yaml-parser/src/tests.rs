use super::*;

fn scalar(style: ScalarStyle) -> EventKind {
    EventKind::Scalar(Scalar {
        style,
        multiline: false,
        has_escapes: false,
    })
}

fn events(source: &str) -> Vec<(EventKind, &str, bool)> {
    let mut out = Vec::new();
    let mut cursor = 0;
    let mut depth = 0usize;
    parse(source, &mut |event: Event| {
        assert!(event.range.start >= cursor);
        cursor = event.range.end;
        match event.kind {
            EventKind::CollectionStart { .. } => depth += 1,
            EventKind::CollectionEnd => depth = depth.checked_sub(1).unwrap(),
            _ => {}
        }
        out.push((event.kind, event.text(source), event.is_key));
    });
    assert_eq!(depth, 0);
    out
}

#[test]
fn multiline_ranges_count_utf8_bytes_and_both_crlf_bytes() {
    let source = "# 茶\r\n'一\r\n 二'";
    let mut value = None;
    parse(source, &mut |event: Event| {
        if matches!(event.kind, EventKind::Scalar(_)) {
            value = Some(event);
        }
    });
    let value = value.unwrap();
    assert_eq!(value.range, (7_u32..18).into());
    assert_eq!(value.text(source), "'一\r\n 二'");
}

#[test]
fn nested_collections_emit_boundaries_and_scalar_roles_in_source_order() {
    use EventKind::*;
    let source = "- 名称: ['tea', \"珈琲\"] # menu\r\n";
    assert_eq!(
        events(source),
        [
            (
                CollectionStart {
                    kind: CollectionKind::Sequence,
                    style: CollectionStyle::Block
                },
                "",
                false
            ),
            (SequenceEntry, "-", false),
            (
                CollectionStart {
                    kind: CollectionKind::Mapping,
                    style: CollectionStyle::Block
                },
                "",
                false
            ),
            (scalar(ScalarStyle::Plain), "名称", true),
            (MappingValue, ":", false),
            (
                CollectionStart {
                    kind: CollectionKind::Sequence,
                    style: CollectionStyle::Flow
                },
                "[",
                false
            ),
            (scalar(ScalarStyle::SingleQuoted), "'tea'", false),
            (FlowEntry, ",", false),
            (scalar(ScalarStyle::DoubleQuoted), "\"珈琲\"", false),
            (CollectionEnd, "]", false),
            (Comment, "# menu", false),
            (CollectionEnd, "", false),
            (CollectionEnd, "", false),
        ]
    );
}

#[test]
fn flow_continuations_and_nested_quoted_delimiters_keep_their_roles() {
    let source = "[? multi\n key : value, true\n story, {field\n %: 1\n}, last\n# note\n]";
    let scalars = events(source)
        .into_iter()
        .filter_map(|(kind, text, key)| matches!(kind, EventKind::Scalar(_)).then_some((text, key)))
        .collect::<Vec<_>>();
    assert_eq!(
        scalars,
        [
            ("multi\n key", true),
            ("value", false),
            ("true\n story", false),
            ("field\n %", true),
            ("1", false),
            ("last", false),
        ]
    );

    let source = "&key [x, {y: ']'}] : value\n";
    let syntax = events(source);
    assert_eq!(syntax[1], (EventKind::Anchor, "&key", false));
    assert_eq!(
        syntax[2],
        (
            EventKind::CollectionStart {
                kind: CollectionKind::Sequence,
                style: CollectionStyle::Flow,
            },
            "[",
            true
        )
    );
    assert_eq!(
        syntax[syntax.len() - 2],
        (scalar(ScalarStyle::Plain), "value", false)
    );
}

#[test]
fn only_sequence_items_fold_indented_dashes() {
    let source = concat!(
        "- alpha\n  - beta\n- key: gamma\n    - delta\n",
        "---\n? - first\n   - second\n: - outer\n   - inner\n",
    );
    let scalars = events(source)
        .into_iter()
        .filter_map(|(kind, text, _)| matches!(kind, EventKind::Scalar(_)).then_some(text))
        .collect::<Vec<_>>();
    assert_eq!(
        scalars,
        [
            "alpha\n  - beta",
            "key",
            "gamma",
            "delta",
            "first\n   - second",
            "outer\n   - inner",
        ]
    );
}

#[test]
fn multiline_flow_keys_keep_escapes_from_intermediate_lines() {
    let syntax = events("[\"first\n  second\\n\n  third\":value]");
    assert!(syntax.contains(&(
        EventKind::Scalar(Scalar {
            style: ScalarStyle::DoubleQuoted,
            multiline: true,
            has_escapes: true,
        }),
        "\"first\n  second\\n\n  third\"",
        true,
    )));
    assert!(syntax.contains(&(scalar(ScalarStyle::Plain), "value", false)));
}

#[test]
fn comments_preserve_adjacent_flow_values_but_commas_reset_them() {
    let syntax = events("['key' # gap\r\n :value, [a] # gap\n :other, 'x', :plain, plain:word]");
    let tokens = syntax
        .into_iter()
        .filter_map(|(kind, text, _)| {
            matches!(kind, EventKind::Scalar(_) | EventKind::MappingValue).then_some(text)
        })
        .collect::<Vec<_>>();
    assert_eq!(
        tokens,
        [
            "'key'",
            ":",
            "value",
            "a",
            ":",
            "other",
            "'x'",
            ":plain",
            "plain:word"
        ]
    );
}

#[test]
fn block_body_indent_is_relative_to_the_owner_across_property_lines() {
    let source = "outer:\n  nested:\n     !tag\n# note\n    >1\n   body\n  sibling: ok\n";
    let syntax = events(source);
    assert!(syntax.contains(&(EventKind::Tag, "!tag", false)));
    assert!(syntax.contains(&(EventKind::BlockHeader, ">1", false)));
    assert!(syntax.contains(&(
        EventKind::BlockBody(BlockBody {
            content_indent: 3,
            explicit_indent: true,
        }),
        "   body\n",
        false
    )));
    assert!(syntax.contains(&(scalar(ScalarStyle::Plain), "sibling", true)));
}

#[test]
fn document_markers_require_separation_and_column_zero() {
    let syntax = events("---text\n...more\n---\n  ...\n...\n");
    assert_eq!(
        syntax,
        [
            (
                EventKind::Scalar(Scalar {
                    style: ScalarStyle::Plain,
                    multiline: true,
                    has_escapes: false,
                }),
                "---text\n...more",
                false,
            ),
            (EventKind::DocumentStart, "---", false),
            (scalar(ScalarStyle::Plain), "...", false),
            (EventKind::DocumentEnd, "...", false),
        ]
    );
}

#[test]
fn document_markers_close_unfinished_quotes_and_collections() {
    let syntax = events("a: [\"unfinished\n---\n- x\n...\n");
    let at = syntax
        .iter()
        .position(|(kind, _, _)| *kind == EventKind::DocumentStart)
        .unwrap();
    assert_eq!(
        syntax[at - 3..at],
        [
            (
                EventKind::Scalar(crate::Scalar {
                    style: ScalarStyle::DoubleQuoted,
                    multiline: true,
                    has_escapes: false,
                }),
                "\"unfinished\n",
                false
            ),
            (EventKind::CollectionEnd, "", false),
            (EventKind::CollectionEnd, "", false),
        ]
    );
    assert_eq!(syntax.last(), Some(&(EventKind::DocumentEnd, "...", false)));
}

#[test]
fn collection_keys_keep_their_role_without_marking_sequence_items_as_keys() {
    use EventKind::*;
    for source in ["{[a, b]: 1}", "[? [a, b] : 1]", "? - a\n  - b\n: 1\n"] {
        let syntax = events(source);
        assert!(
            syntax.iter().any(|(kind, _, key)| *key
                && matches!(
                    kind,
                    CollectionStart {
                        kind: CollectionKind::Sequence,
                        ..
                    }
                )),
            "{source}"
        );
        assert!(syntax.contains(&(scalar(ScalarStyle::Plain), "a", false)));
        assert!(syntax.contains(&(scalar(ScalarStyle::Plain), "b", false)));
    }
    assert!(events("{*name : one}").contains(&(Alias, "*name", true)));
}

#[test]
fn mixed_line_endings_preserve_block_boundaries_and_original_bytes() {
    let source = "a: |\r  one\r\n  二\nb: 42\r";
    let syntax = events(source);
    assert!(syntax.iter().any(|(kind, text, _)| {
        matches!(kind, EventKind::BlockBody(_)) && *text == "  one\r\n  二\n"
    }));
    assert!(syntax.contains(&(scalar(ScalarStyle::Plain), "b", true)));
    assert!(syntax.contains(&(scalar(ScalarStyle::Plain), "42", false)));
}

#[test]
fn plain_scalar_separators_can_cross_a_word_boundary() {
    let syntax = events("abcdefg: abcdefg:word # note\n");
    assert!(syntax.contains(&(scalar(ScalarStyle::Plain), "abcdefg", true)));
    assert!(syntax.contains(&(scalar(ScalarStyle::Plain), "abcdefg:word", false)));
    assert!(syntax.contains(&(EventKind::Comment, "# note", false)));
}

#[test]
fn scalar_boundaries_preserve_embedded_delimiters_and_escapes() {
    let syntax =
        events("[https://example.org/a#b, '1234567''ok', \"123456789abcdef\\\"ok\"] # tail\r\n");
    assert!(syntax.contains(&(scalar(ScalarStyle::Plain), "https://example.org/a#b", false)));
    assert!(syntax.contains(&(
        EventKind::Scalar(crate::Scalar {
            style: ScalarStyle::SingleQuoted,
            multiline: false,
            has_escapes: true,
        }),
        "'1234567''ok'",
        false
    )));
    assert!(syntax.contains(&(
        EventKind::Scalar(crate::Scalar {
            style: ScalarStyle::DoubleQuoted,
            multiline: false,
            has_escapes: true,
        }),
        "\"123456789abcdef\\\"ok\"",
        false
    )));
    assert!(syntax.contains(&(EventKind::Comment, "# tail", false)));

    let syntax = events("name: \"unfinished\\");
    assert!(syntax.contains(&(
        EventKind::Scalar(crate::Scalar {
            style: ScalarStyle::DoubleQuoted,
            multiline: false,
            has_escapes: true,
        }),
        "\"unfinished\\",
        false
    )));
}

#[test]
fn block_indentation_stops_before_tabs_and_multibyte_text() {
    let syntax = events("body: |\n                \tfirst\n                二\nend: value\n");
    assert!(syntax.contains(&(
        EventKind::BlockBody(BlockBody {
            content_indent: 16,
            explicit_indent: false,
        }),
        "                \tfirst\n                二\n",
        false
    )));
    assert!(syntax.contains(&(scalar(ScalarStyle::Plain), "end", true)));
}

#[test]
fn multiline_tracks_physical_breaks_in_the_emitted_range() {
    for source in [
        "x: a\n\nnext: b\n",
        "x: a\r\n  b\n",
        "[alpha\n , beta\n gamma]",
        "x: \"escaped\\n\"",
        "x: \"open",
        "x: \"open\r\n---\n",
        "x: 'a\rb'",
    ] {
        for (kind, text, _) in events(source) {
            if let EventKind::Scalar(scalar) = kind {
                assert_eq!(scalar.multiline, text.contains(['\r', '\n']), "{text:?}");
            }
        }
    }
}

#[test]
fn escape_markers_survive_continuations_and_incomplete_quotes() {
    for (source, expected) in [
        ("no\\escape", false),
        ("'a\\b'", false),
        ("'it''s'", true),
        ("'a\r\n b''c'", true),
        ("\"abc\"", false),
        ("\"a\\q\"", true),
        ("\"a\\\r\n b\"", true),
        ("\"a\n b\\n\"", true),
        ("\"open\\", true),
    ] {
        let [(EventKind::Scalar(scalar), _, _)] = events(source)[..] else {
            panic!("expected a single scalar in {source:?}");
        };
        assert_eq!(scalar.has_escapes, expected, "{source:?}");
    }
}

#[test]
fn nested_flows_restore_the_outer_role_across_properties_and_implicit_pairs() {
    let syntax =
        events("root: [{*a : [!tag x, &b y], tail: z}, 'pair':value, plain:word]\n---\nend: yes\n");
    assert!(syntax.contains(&(EventKind::Alias, "*a", true)));
    assert!(syntax.contains(&(EventKind::Tag, "!tag", false)));
    assert!(syntax.contains(&(EventKind::Anchor, "&b", false)));
    let roles = syntax
        .into_iter()
        .filter_map(|(kind, text, key)| matches!(kind, EventKind::Scalar(_)).then_some((text, key)))
        .collect::<Vec<_>>();
    assert_eq!(
        roles,
        [
            ("root", true),
            ("x", false),
            ("y", false),
            ("tail", true),
            ("z", false),
            ("'pair'", true),
            ("value", false),
            ("plain:word", false),
            ("end", true),
            ("yes", false),
        ]
    );
}
