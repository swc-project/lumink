use lumink_core::{Mode, SyntaxMode, tokenize, tokenize_with_syntax};
use lumink_language_yaml::Yaml;
use lumink_test_support::{fixtures, textmate};
use serde_json::Value;
use swc_next_yaml_parser::span_text;

fn inputs() -> Vec<fixtures::Input> {
    fixtures::inputs(env!("CARGO_MANIFEST_DIR"), "", &["yaml", "yml"])
}

fn reference(input: &fixtures::Input, producer: &str) -> String {
    let snapshot = input.read(producer, "tsv");
    let header = snapshot.lines().next().unwrap().strip_prefix("# ").unwrap();
    let metadata: Value = serde_json::from_str(header).unwrap();
    let source = &metadata["source"];
    assert_eq!(
        source["sha256"],
        fixtures::sha256(&input.source),
        "{}: {producer} source checksum",
        input.name
    );
    assert_eq!(source["byteLength"], input.source.len(), "{}", input.name);
    snapshot
}

#[test]
fn zed_captures_match_the_upstream_query_order() {
    for input in inputs() {
        let snapshot = reference(&input, "zed");
        let document = tokenize(&mut Yaml, &input.source, Mode::Combined)
            .unwrap_or_else(|error| panic!("{}: {error}", input.name));
        let captures = document.captures().unwrap();
        let rows = snapshot.lines().skip(1);
        assert_eq!(captures.len(), rows.clone().count(), "{}", input.name);
        for (index, (capture, row)) in captures.iter().zip(rows).enumerate() {
            let mut fields = row.splitn(3, '\t');
            let start = fields.next().unwrap().parse::<u32>().unwrap();
            let end = fields.next().unwrap().parse::<u32>().unwrap();
            let name = fields.next().unwrap();
            let actual_name = document.metadata().capture_names[capture.kind.0 as usize];
            assert_eq!(
                (capture.range.start, capture.range.end, actual_name),
                (start, end, name),
                "{}: capture {index}",
                input.name
            );
        }
    }
}

#[test]
fn textmate_matches_the_complete_vscode_scope_stack() {
    for input in inputs() {
        let snapshot = reference(&input, "textmate");
        let document =
            tokenize_with_syntax(&mut Yaml, &input.source, Mode::Combined, SyntaxMode::Vscode)
                .unwrap_or_else(|error| panic!("{}: {error}", input.name));
        textmate::assert_scopes(&input.name, &document, &snapshot);
    }
}

fn vscode_runs(source: &str) -> Vec<(&str, Vec<&'static str>)> {
    let document =
        tokenize_with_syntax(&mut Yaml, source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap();
    let mut cursor = 0;
    let mut runs = Vec::new();
    for (range, stack) in document.vscode_syntax().unwrap().runs() {
        let start = range.start as usize;
        let end = range.end as usize;
        assert!(cursor <= start && start < end, "{source:?} at {range:?}");
        assert!(source[cursor..start].trim_matches(['\r', '\n']).is_empty());
        assert!(!source[start..end].contains(['\r', '\n']));
        runs.push((&source[start..end], stack.to_vec()));
        cursor = end;
    }
    assert!(source[cursor..].trim_matches(['\r', '\n']).is_empty());
    runs
}

#[test]
fn nested_flow_pairs_recover_at_the_next_sequence_entry() {
    let partial = vscode_runs("[? : r:");
    assert!(partial.ends_with(&vscode_runs("[r:")[1..]));
    let (text, scopes) = partial.last().unwrap();
    assert_eq!(*text, ":");
    assert!(scopes.ends_with(&[
        "meta.flow.map.implicit.yaml",
        "meta.flow.pair.value.yaml",
        "punctuation.separator.map.value.yaml",
    ]));

    let complete = vscode_runs("[? : r: value, next]");
    assert!(complete.starts_with(&partial));
    assert!(complete.ends_with(&vscode_runs("[next]")[1..]));
}

#[test]
fn empty_flow_keys_keep_the_first_line_outside_the_block_mapping() {
    for (key, collection) in [
        ("[]", "meta.flow.sequence.yaml"),
        ("{}", "meta.flow.mapping.yaml"),
    ] {
        let simple = format!("{key}:");
        let expected = vscode_runs(&simple);
        assert_eq!(expected.len(), 3);
        assert!(
            expected[..2]
                .iter()
                .all(|(_, stack)| stack.contains(&collection))
        );
        assert_eq!(vscode_runs(&format!("{simple}\n")), expected);

        for tail in [" 1 # hi", " text  "] {
            let first = format!("{simple}{tail}");
            let next = "next: true";
            let mut expected = vscode_runs(&first);
            expected.extend(vscode_runs(next));
            for newline in ["\n", "\r\n", "\r"] {
                assert_eq!(vscode_runs(&format!("{first}{newline}{next}")), expected);
            }
        }
    }
}

#[test]
fn delayed_mapping_waits_for_multiline_values_to_close() {
    let next = "next: true";
    for entry in ["[]: [x,\n  y]", "{}: |\n  value"] {
        let source = format!("{entry}\n{next}");
        let runs = vscode_runs(&source);
        let split = runs.iter().position(|(text, _)| *text == "next").unwrap();
        assert!(
            runs[..split]
                .iter()
                .all(|(_, stack)| !stack.contains(&"meta.mapping.yaml"))
        );
        assert_eq!(runs[split..], vscode_runs(next));
    }
}

#[test]
fn delayed_mapping_respects_the_block_scalar_comment_boundary() {
    let next = "next: true";
    for (entry, parent) in [
        ("[]: |\n  text", "meta.scalar.yaml"),
        ("{}: >\n", "meta.scalar.yaml"),
        ("{}: >", "meta.mapping.yaml"),
        ("[]: |2\n  text", "meta.mapping.yaml"),
    ] {
        let first = format!("{entry}\n# comment");
        let source = format!("{first}\n{next}");
        let runs = vscode_runs(&source);
        let mut expected = vscode_runs(&first);
        let (text, scopes) = expected.last().unwrap();
        assert_eq!(*text, " comment");
        assert_eq!(
            scopes,
            &[
                "source.yaml",
                "meta.stream.yaml",
                "meta.document.yaml",
                parent,
                "comment.line.number-sign.yaml",
            ]
        );
        expected.extend(vscode_runs(next));
        assert_eq!(runs, expected);
    }
}

#[test]
fn indentation_follows_ancestors_across_sibling_collections() {
    let source = concat!(
        "first:\n  nested:\n    child:\n      leaf: a\n",
        "second:\n  - child:\n      leaf: b\n  - child:\n      leaf: c\n",
    );
    let document =
        tokenize_with_syntax(&mut Yaml, source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap();
    // The innermost mapping is the same in all three cases. Only the
    // latter two share the enclosing sequence and its indentation stack.
    let in_sequence: Vec<_> = document
        .vscode_syntax()
        .unwrap()
        .runs()
        .filter(|(range, scopes)| {
            scopes.leaf() == Some("punctuation.whitespace.indentation.yaml")
                && source[range.end as usize..].starts_with("leaf:")
        })
        .map(|(_, scopes)| scopes.contains("meta.block.sequence.yaml"))
        .collect();
    assert_eq!(in_sequence, [false, true, true]);
}

#[test]
fn indentation_only_switches_versions_between_documents() {
    // The second mapping first uses its indentation after a stray directive.
    // Only the next document's header can change the version.
    let source = concat!(
        "a:\n  x: y\n\tz: 1\n%YAML 1.1\n  # end\n",
        "...\n%YAML 1.1\n---\na:\n  x: y\n",
    );
    let document =
        tokenize_with_syntax(&mut Yaml, source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap();
    let versions: Vec<_> = document
        .vscode_syntax()
        .unwrap()
        .runs()
        .filter(|(_, scopes)| scopes.leaf() == Some("punctuation.whitespace.indentation.yaml"))
        .map(|(_, scopes)| scopes.contains("meta.1.1.yaml"))
        .collect();
    assert_eq!(versions, [false, false, true]);
}

#[test]
fn only_line_start_directives_change_the_yaml_version() {
    for (prefix, directive) in [
        ("", true),
        ("\u{feff}", true),
        ("\t", false),
        ("\u{feff}\t", false),
    ] {
        let source = format!("{prefix}%YAML\t1.1\n---\nflag: on");
        let runs = vscode_runs(&source);
        let (value, scopes) = runs.last().unwrap();
        assert_eq!(*value, "on");
        assert_eq!(scopes.contains(&"meta.1.1.yaml"), directive, "{prefix:?}");
        assert_eq!(
            scopes.contains(&"constant.language.boolean.yaml"),
            directive,
            "{prefix:?}"
        );

        // Zed skips directives and highlights a recovered plain scalar as a string.
        let document = tokenize(&mut Yaml, &source, Mode::SyntaxOnly).unwrap();
        let marker = document
            .captures()
            .unwrap()
            .iter()
            .find(|capture| span_text(&source, capture.range) == "%YAML\t1.1");
        assert_eq!(
            marker.map(|capture| document.metadata().capture_names[capture.kind.0 as usize]),
            (!directive).then_some("string"),
            "{prefix:?}"
        );
    }
}

#[test]
fn misplaced_version_directives_preserve_the_document_version() {
    for (source, legacy) in [
        ("a: 1\n%YAML 1.1\nb: on", false),
        ("%YAML 1.1\n---\n%YAML 1.2\nb: on", true),
    ] {
        let document =
            tokenize_with_syntax(&mut Yaml, source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap();
        let (span, stack) = document.vscode_syntax().unwrap().runs().last().unwrap();
        assert_eq!(&source[span.start as usize..span.end as usize], "on");
        assert_eq!(stack.contains("constant.language.boolean.yaml"), legacy);
        assert_eq!(stack.contains("meta.1.1.yaml"), legacy);
        assert!(!stack.contains("meta.1.2.yaml"));
        assert!(!stack.contains("meta.directives.yaml"));
    }
}

#[test]
fn misplaced_tag_directives_only_cover_their_own_tokens() {
    let source = "---\n%TAG !e! a # comment\nkey: 1\n%TAG !f! b\n...";
    let document =
        tokenize_with_syntax(&mut Yaml, source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap();
    let scoped: String = document
        .vscode_syntax()
        .unwrap()
        .runs()
        .filter(|(_, stack)| stack.contains("meta.directives.yaml"))
        .map(|(span, _)| &source[span.start as usize..span.end as usize])
        .collect();
    assert_eq!(scoped, "%TAG !e! a%TAG !f! b");
}

#[test]
fn multiline_escapes_and_tag_delimiters_follow_source_order() {
    let source = "key: !<a%20b> \"a\\n  \r\n  b\\t\\   \n  c\"\n";
    let document =
        tokenize_with_syntax(&mut Yaml, source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap();
    let spans: Vec<_> = document
        .vscode_syntax()
        .unwrap()
        .runs()
        .filter(|(_, scopes)| {
            scopes.contains("constant.character.escape.unicode.8-bit.yaml")
                || scopes.contains("punctuation.definition.tag.end.yaml")
                || scopes.contains("constant.character.escape.yaml")
                || scopes.contains("string.quoted.double.yaml")
                    && scopes.contains("punctuation.whitespace.separator.yaml")
        })
        .map(|(range, _)| &source[range.start as usize..range.end as usize])
        .collect();
    assert_eq!(
        spans,
        ["%20", ">", "\\n", "  ", "  ", "\\t", "\\ ", "  ", "  "]
    );
}

#[test]
fn bom_shifts_source_spans_without_changing_indentation() {
    let source = "root:\n  nested:\n    - first\n    - second\n  next: true\n";
    let with_bom = format!("\u{feff}{source}");
    let offset = '\u{feff}'.len_utf8() as u32;
    let syntax = SyntaxMode::Vscode;
    let plain = tokenize_with_syntax(&mut Yaml, source, Mode::SyntaxOnly, syntax).unwrap();
    let marked = tokenize_with_syntax(&mut Yaml, &with_bom, Mode::SyntaxOnly, syntax).unwrap();
    let mut runs = marked.vscode_syntax().unwrap().runs();
    assert_eq!(runs.next().unwrap().0, (0..offset).into());
    for (span, scopes) in plain.vscode_syntax().unwrap().runs() {
        let shifted = (span.start + offset..span.end + offset).into();
        assert_eq!(runs.next(), Some((shifted, scopes)));
    }
    assert!(runs.next().is_none());
}

#[test]
fn block_scalars_keep_spaces_beyond_the_explicit_indent() {
    let source = "root:\n  explicit: |2-\n      first\n  detected: |-\n      second\n";
    let document =
        tokenize_with_syntax(&mut Yaml, source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap();
    let content: Vec<_> = document
        .vscode_syntax()
        .unwrap()
        .runs()
        .filter(|(_, stack)| stack.leaf() == Some("string.unquoted.block.yaml"))
        .map(|(span, _)| span_text(source, span))
        .collect();
    assert_eq!(content, ["  first", "second"]);
}

#[test]
fn legacy_tag_prefixes_are_only_recognized_outside_percent_escapes() {
    let source = "%YAML:1.0\n---\nkey: !abc%a^b^c value\n";
    let runs = vscode_runs(source);
    let invalid = "invalid.illegal.constant.character.escape.unicode.8-bit.yaml";
    let prefix = "punctuation.definition.tag.prefix.yaml";
    let parts: Vec<_> = runs
        .iter()
        .filter_map(|(text, stack)| {
            let scope = *stack.last()?;
            (scope == invalid || scope == prefix).then_some((*text, scope))
        })
        .collect();
    assert_eq!(parts, [("%a^", invalid), ("^", prefix)]);
}
