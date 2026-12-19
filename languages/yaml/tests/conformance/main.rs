use lumink_core::{Mode, SyntaxMode, tokenize, tokenize_with_syntax};
use lumink_language_yaml::Yaml;
use lumink_test_support::{fixtures, textmate};
use serde_json::Value;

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
