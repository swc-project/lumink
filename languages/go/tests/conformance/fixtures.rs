//! Check the two editor vocabularies and semantic overlay on complete files.

use std::{fs, path::Path};

use lumink_core::{Highlighter, Language, Mode, SemanticToken, Theme, TokenStreams};
use lumink_language_go::Go;
use lumink_parser_go::{Span, span_text};
use lumink_test_support::fixtures::inputs;

use super::PARSER_DIR;

#[test]
fn complete_files_highlight_in_both_modes() {
    for group in ["", "syntax", "zed"] {
        for input in inputs(env!("CARGO_MANIFEST_DIR"), group, &["go"]) {
            check_fixture(&input.name, &input.source);
        }
    }
    for input in inputs(PARSER_DIR, "", &["go"]) {
        check_fixture(&input.name, &input.source);
    }
}

#[test]
fn standard_library_bindings() {
    let fixtures = Path::new(PARSER_DIR).join("tests/fixtures/go");
    for file in [
        "src/strings/builder.go",
        "src/strings/replace.go",
        "src/strings/strings.go",
    ] {
        let source = fs::read_to_string(fixtures.join(file)).unwrap();
        check_fixture(file, &source);
    }
}

#[test]
fn generic_calls_and_control_headers_highlight_in_both_modes() {
    let source = r#"package sample
type Pair[A, B any] struct { Left A; Right B }
func (p *Pair[A, B]) Read() A { return p.Left }
func Choose[T ~int | ~float64](x T) T { return x }
func use(xs []int, i int) {
    if x := xs[i]; x > 0 { _ = Choose[int](x) }
    pair := Pair[int, string]{Left: 3, Right: "字"}
    _ = pair.Read()
    _ = xs[i:len(xs):cap(xs)]
}"#;
    check_fixture("generic calls", source);
}

fn check_fixture(file: &str, source: &str) {
    let theme = Theme::from_bytes(lumink_themes::github_dark()).unwrap();
    for mode in [Mode::SyntaxOnly, Mode::Combined] {
        let document = Highlighter::with_mode(Go, &theme, mode)
            .unwrap()
            .highlight_document(source)
            .unwrap();
        assert!(
            !document.tokens().captures().unwrap().is_empty(),
            "{file} {mode:?}"
        );
        let mut end = 0;
        for span in document.styled().spans() {
            assert_eq!(end, span.range.start, "{file} {mode:?}");
            assert!(!source[span.range.clone()].is_empty(), "{file} {mode:?}");
            end = span.range.end;
        }
        assert_eq!(end, source.len(), "{file} {mode:?}");
        let semantic = document.tokens().semantic_tokens();
        if mode == Mode::SyntaxOnly {
            assert!(semantic.is_empty(), "{file}");
        } else {
            assert!(!semantic.is_empty(), "{file}");
            assert_eq!(
                semantic,
                Go.collect_semantic_tokens(source).unwrap(),
                "{file}"
            );
            let mut end = 0;
            for token in semantic {
                assert!(token.range.start >= end, "{file}");
                assert!(!span_text(source, token.range).is_empty(), "{file}");
                end = token.range.end;
            }
            check_bindings(file, source, semantic);
        }
        let TokenStreams::Vscode {
            syntax,
            semantic: alternate,
        } = Go.collect_vscode_tokens(source, mode).unwrap().unwrap()
        else {
            unreachable!()
        };
        assert_eq!(semantic, alternate, "{file} {mode:?}");
        assert!(syntax.runs().len() > 0, "{file} {mode:?}");
        let mut end = 0;
        for (range, _) in syntax.runs() {
            assert!(
                range.start >= end && !span_text(source, range).is_empty(),
                "{file} {range:?}"
            );
            end = range.end;
        }
    }
}

fn check_bindings(file: &str, source: &str, tokens: &[SemanticToken]) {
    let legend = &Go.metadata().legend;
    let expect = |start: usize, text: &str, kind: &str, modifiers: &[&str]| {
        let range = Span::from(start as u32..(start + text.len()) as u32);
        assert_eq!(span_text(source, range), text, "{file} {range:?}");
        let i = tokens
            .binary_search_by_key(&range.start, |t| t.range.start)
            .unwrap_or_else(|_| panic!("{file}: missing {text} at {range:?}"));
        let token = tokens[i];
        assert_eq!(token.range, range, "{file} {text}");
        assert_eq!(
            legend.token_types[token.kind.0 as usize], kind,
            "{file} {text} {range:?}"
        );
        let flags: Vec<_> = legend
            .token_modifiers
            .iter()
            .enumerate()
            .filter_map(|(i, &flag)| (token.modifiers & (1 << i) != 0).then_some(flag))
            .collect();
        assert_eq!(flags, modifiers, "{file} {text} {range:?}");
    };
    let qualified = |text: &str, kind: &str, flags: &[&str]| {
        let (package, member) = text.split_once('.').unwrap();
        assert!(source.contains(text), "{file} {text}");
        for (start, _) in source.match_indices(text) {
            expect(start, package, "namespace", &[]);
            expect(start + package.len() + 1, member, kind, flags);
        }
    };
    match file {
        "syntax/heap.go" => qualified("sort.Interface", "type", &[]),
        "syntax/slices.go" => {
            qualified("cmp.Ordered", "type", &[]);
            qualified("unsafe.Pointer", "type", &["pointer"]);
            expect(
                source.find(r#""unsafe""#).unwrap() + 1,
                "unsafe",
                "namespace",
                &[],
            );
            expect(
                source.find("unsafe.Sizeof").unwrap(),
                "unsafe",
                "namespace",
                &[],
            );
        }
        "syntax/inventory.go" => {
            qualified("alias.Writer", "type", &[]);
            qualified("alias.Closer", "type", &[]);
            // Pair[int, string] substitutes int for A.
            let start = source.find("local.Left").unwrap() + "local.".len();
            expect(start, "Left", "property", &["number"]);
        }
        "zed/import-roles.go" => {
            qualified("named.External", "property", &["definition"]);
            qualified("ordinary.Item", "property", &["definition", "pointer"]);
        }
        _ => {}
    }

    // go/types 1.27.5 groups each string index variable's definition and
    // uses on one row, in that order. Positions are UTF-8 byte offsets.
    const BINDINGS: &str = include_str!("expectations/strings.tsv");
    for line in BINDINGS.lines().skip(1) {
        let mut columns = line.split('\t');
        if columns.next() != Some(file) {
            continue;
        }
        let name = columns.next().unwrap();
        let role = columns.next().unwrap();
        for (i, pos) in columns.next().unwrap().split_ascii_whitespace().enumerate() {
            let start = pos.parse().unwrap();
            match role {
                "byte" if i == 0 => expect(start, name, "variable", &["definition", "number"]),
                "shadowed-byte" if i == 0 => expect(
                    start,
                    name,
                    "variable",
                    &["definition", "number", "shadowing"],
                ),
                "byte" | "shadowed-byte" => expect(start, name, "variable", &["number"]),
                "type" => expect(start, name, "type", &[]),
                "pointer" => expect(start, name, "type", &["pointer"]),
                "import" | "namespace" => expect(start, name, "namespace", &[]),
                other => panic!("unexpected Go binding {other}"),
            }
        }
    }
}
