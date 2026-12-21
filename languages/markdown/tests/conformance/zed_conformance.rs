use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    path::Path,
};

use lumink_core::{
    ByteRange, Capture, Language, Mode, PositionEncoding, SyntaxMode, TokenStreams,
    encode_semantic_tokens, tokenize, tokenize_with_syntax,
};
use lumink_language_markdown::Markdown;
use serde_json::Value;

use lumink_test_support::fixtures::{self, Input};

fn inputs() -> Vec<Input> {
    fixtures::inputs(env!("CARGO_MANIFEST_DIR"), "", &["md"])
}

fn range(row: &Value) -> (usize, usize) {
    (
        row["start"].as_u64().unwrap() as usize,
        row["end"].as_u64().unwrap() as usize,
    )
}

#[test]
fn reference_identity_sources_and_ranges_are_intact() {
    let corpus = inputs();
    let sources: BTreeMap<_, _> = corpus
        .iter()
        .map(|input| (input.name.as_str(), input.source.as_str()))
        .collect();
    for row in include_str!("expectations/roles.tsv")
        .lines()
        .filter(|row| !row.starts_with('#'))
    {
        let fields: Vec<_> = row.split('\t').collect();
        let [file, selection, role, start, end, text] = fields[..] else {
            panic!("invalid selection: {row}")
        };
        assert!(matches!(selection, "expected" | "forbidden") && !role.is_empty());
        let range = start.parse::<usize>().unwrap()..end.parse::<usize>().unwrap();
        assert_eq!(
            sources[file].get(range).unwrap(),
            serde_json::from_str::<String>(text).unwrap(),
            "{file}"
        );
    }
    for input in corpus {
        let id = &input.name;
        let source = input.source.as_str();
        let case: Value = serde_json::from_str(&input.read("zed", "json")).unwrap();
        assert_eq!(case["source_sha256"], fixtures::sha256(source), "{id}");
        let captures = case["raw_captures"].as_array().unwrap();
        for capture in captures {
            let (start, end) = range(capture);
            assert!(
                start <= end && source.get(start..end).is_some(),
                "{id}: {capture}"
            );
            assert!(
                Markdown
                    .metadata()
                    .capture_names
                    .contains(&capture["capture"].as_str().unwrap()),
                "{id}: {capture}"
            );
        }
    }
}

#[test]
fn every_fixture_retains_source_and_empty_semantics_in_both_syntax_modes() {
    assert_eq!(Markdown.metadata().language, "markdown");
    assert!(Markdown.metadata().legend.token_types.is_empty());
    assert!(Markdown.metadata().legend.token_modifiers.is_empty());
    for input in inputs() {
        let id = Path::new(&input.name)
            .file_stem()
            .unwrap()
            .to_str()
            .unwrap();
        let source = input.source.as_str();
        let semantic_only = tokenize(&mut Markdown, source, Mode::SemanticOnly).unwrap();
        assert_eq!(semantic_only.source(), source, "{id}");
        assert!(semantic_only.semantic_tokens().is_empty(), "{id}");
        assert!(semantic_only.captures().is_none(), "{id}");
        for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
            let document = tokenize_with_syntax(&mut Markdown, source, Mode::Combined, syntax)
                .unwrap_or_else(|error| panic!("{id} {syntax:?}: {error}"));
            assert_eq!(document.source(), source, "{id}");
            assert!(document.semantic_tokens().is_empty(), "{id}");
            assert_eq!(document.syntax_mode(), Some(syntax), "{id}");
            for encoding in [PositionEncoding::Utf8, PositionEncoding::Utf16] {
                assert!(
                    encode_semantic_tokens(&document, encoding)
                        .unwrap()
                        .is_empty(),
                    "{id}"
                );
            }
            match syntax {
                SyntaxMode::Zed => {
                    for capture in document.captures().unwrap() {
                        let start = capture.range.start as usize;
                        let end = capture.range.end as usize;
                        assert!(start < end && source.get(start..end).is_some(), "{id}");
                    }
                }
                SyntaxMode::Vscode => {
                    for (range, scopes) in document.vscode_syntax().unwrap().runs() {
                        let text = source
                            .get(range.start as usize..range.end as usize)
                            .unwrap();
                        assert!(!text.is_empty() && !text.contains(['\r', '\n']), "{id}");
                        assert_eq!(scopes.iter_rev().last(), Some("text.html.markdown"), "{id}");
                    }
                }
            }
        }
    }
}

// Inspect the language output before core can repair an out-of-order stream.
fn raw_captures(source: &str) -> Vec<Capture> {
    let TokenStreams::Zed { captures, .. } =
        Markdown.collect_tokens(source, Mode::SyntaxOnly).unwrap()
    else {
        unreachable!()
    };
    assert!(
        captures.is_sorted_by_key(|c| (c.range.start, Reverse(c.range.end))),
        "out of order for {source:?}: {captures:?}"
    );
    captures
}

#[test]
fn zed_captures_are_emitted_in_source_order() {
    for input in inputs() {
        raw_captures(&input.source);
    }
    for source in [
        "> a\nlazy\n> *b*\n",
        "> - a\n>   \n>   ```js\n>   x\n>   ```\n",
        "    a\n    b\n\n    c\n",
        "[*x*][id]\n\n[id]: /u\n",
        "[**x** ![*alt*](img)](<url> \"title\")\n",
    ] {
        raw_captures(source);
    }
}

#[test]
fn setext_keeps_text_before_title_for_equal_ranges() {
    let captures = raw_captures("*hi*\n----\n");
    assert_eq!(captures[1].range, captures[2].range);
    let names = Markdown.metadata().capture_names;
    assert_eq!(names[captures[1].kind.0 as usize], "text");
    assert_eq!(names[captures[2].kind.0 as usize], "title.markup");
}

#[test]
fn link_targets_follow_their_nested_labels() {
    let source = "[![*y*](img)](<u>)\n";
    let names = Markdown.metadata().capture_names;
    let spans: Vec<_> = raw_captures(source)
        .iter()
        .map(|c| {
            (
                names[c.kind.0 as usize],
                &source[c.range.start as usize..c.range.end as usize],
            )
        })
        .collect();
    assert_eq!(
        spans,
        [
            ("text", source),
            ("link_text.markup", "[![*y*](img)](<u>)"),
            ("link_text.markup", "![*y*](img)"),
            ("link_text.markup", "![*y*](img)"),
            ("emphasis.markup", "*y*"),
            ("link_uri.markup", "("),
            ("link_uri.markup", "img"),
            ("link_uri.markup", ")"),
            ("link_uri.markup", "("),
            ("link_uri.markup", "<u>"),
            ("link_uri.markup", ")"),
        ]
    );
}

#[test]
fn continuation_prefixes_and_table_markers_are_emitted_once() {
    let punctuation = |source: &str| {
        raw_captures(source)
            .iter()
            .filter(|c| {
                Markdown.metadata().capture_names[c.kind.0 as usize] == "punctuation.markup"
            })
            .map(|c| (c.range.start, c.range.end))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        punctuation("> -\ta\r\n>\t*b*\r\n>   - `c`\r\n>     **d**\r\n"),
        [(0, 2), (7, 9), (14, 18), (25, 31)]
    );
    let table = "| *a* | `x\\|y` |\n| -- | -- |\n| | [b](c) |\n";
    assert_eq!(
        punctuation(table),
        [0, 6, 15, 17, 19, 20, 22, 24, 25, 27, 29, 31, 40].map(|i| (i, i + 1))
    );
}

#[test]
fn footnote_reference_projects_the_two_link_text_ranges() {
    let source = "[^one]\n";
    let document = tokenize(&mut Markdown, source, Mode::Combined).unwrap();
    let ranges: Vec<_> = document
        .captures()
        .unwrap()
        .iter()
        .filter(|capture| {
            document.metadata().capture_names[capture.kind.0 as usize] == "link_text.markup"
        })
        .map(|capture| capture.range)
        .collect();
    assert_eq!(ranges, [ByteRange::from(0..6), ByteRange::from(1..5)]);
    assert_eq!(&source[1..5], "^one");
}

#[test]
fn task_text_starts_after_marker_spacing_without_affecting_other_items() {
    let source = "- [x]   done\n- plain\n";
    let document = tokenize(&mut Markdown, source, Mode::Combined).unwrap();
    let text: Vec<_> = document
        .captures()
        .unwrap()
        .iter()
        .filter(|capture| document.metadata().capture_names[capture.kind.0 as usize] == "text")
        .map(|capture| &source[capture.range.start as usize..capture.range.end as usize])
        .collect();
    assert_eq!(text, ["done\n", "plain\n"]);
}

#[test]
fn exact_zed_capture_differences_remain_reviewable() {
    let mut differences = String::from(
        "# case\tstart\tend\tsource JSON\treference captures JSON\tnative captures JSON\n",
    );
    for input in inputs() {
        let id = Path::new(&input.name)
            .file_stem()
            .unwrap()
            .to_str()
            .unwrap();
        let source = input.source.as_str();
        let case: Value = serde_json::from_str(&input.read("zed", "json")).unwrap();
        let document = tokenize(&mut Markdown, source, Mode::Combined)
            .unwrap_or_else(|error| panic!("{id}: {error}"));
        let mut expected: BTreeMap<(usize, usize), Vec<&str>> = BTreeMap::new();
        for capture in case["raw_captures"].as_array().unwrap() {
            expected
                .entry(range(capture))
                .or_default()
                .push(capture["capture"].as_str().unwrap());
        }
        let mut actual: BTreeMap<(usize, usize), Vec<&str>> = BTreeMap::new();
        for capture in document.captures().unwrap() {
            let range = (capture.range.start as usize, capture.range.end as usize);
            actual
                .entry(range)
                .or_default()
                .push(document.metadata().capture_names[capture.kind.0 as usize]);
        }
        let ranges: BTreeSet<_> = expected.keys().chain(actual.keys()).copied().collect();
        for (start, end) in ranges {
            let reference = expected
                .get(&(start, end))
                .map(Vec::as_slice)
                .unwrap_or_default();
            let native = actual
                .get(&(start, end))
                .map(Vec::as_slice)
                .unwrap_or_default();
            if reference == native {
                continue;
            }
            writeln!(
                differences,
                "{id}\t{start}\t{end}\t{}\t{}\t{}",
                serde_json::to_string(&source[start..end]).unwrap(),
                serde_json::to_string(reference).unwrap(),
                serde_json::to_string(native).unwrap(),
            )
            .unwrap();
        }
    }
    fixtures::assert_report(
        env!("CARGO_MANIFEST_DIR"),
        "zed-differences.tsv",
        &differences,
    );
}
