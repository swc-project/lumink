use std::fmt::Write;

use super::fixtures::{self, Upstream};
use lumink_core::{
    InvalidOutput, Language, Mode, PositionEncoding, SyntaxMode, TokenizeError,
    encode_semantic_tokens, tokenize_with_syntax,
};
use lumink_language_python::{Python, PythonError};

fn check_header(name: &str, source: &str, reference: &str) {
    let metadata: serde_json::Value = serde_json::from_str(
        reference
            .lines()
            .next()
            .unwrap()
            .strip_prefix("# ")
            .unwrap(),
    )
    .unwrap();
    assert_eq!(metadata["rootScope"], "source.python", "{name}");
    assert_eq!(metadata["source"]["byteLength"], source.len(), "{name}");
    assert_eq!(
        metadata["source"]["sha256"],
        fixtures::source_hash(source),
        "{name}: regenerate the TextMate snapshot for this input"
    );
}

#[test]
fn ordinary_format_strings_preserve_unicode_and_only_style_valid_conversions() {
    for (field, styled) in [
        ("{x!中}", ""),
        ("{x!🙂}", ""),
        ("{x!}", ""),
        ("{x!r}", "!r"),
        ("{x!s}", "!s"),
        ("{x!a}", "!a"),
        ("{x!r:>10}", "!r:>10"),
        ("{x[!r]}", ""),
        ("{x[a:b]}", ""),
    ] {
        let source = format!("text = \"{field}\"\n");
        let document =
            tokenize_with_syntax(&mut Python, &source, Mode::Combined, SyntaxMode::Vscode).unwrap();
        let actual: String = document
            .vscode_syntax()
            .unwrap()
            .runs()
            .filter(|(_, stack)| stack.contains("storage.type.format.python"))
            .map(|(range, _)| &source[range.start as usize..range.end as usize])
            .collect();
        assert_eq!(actual, styled, "{source}");
        let zed =
            tokenize_with_syntax(&mut Python, &source, Mode::Combined, SyntaxMode::Zed).unwrap();
        assert_eq!(document.semantic_tokens(), zed.semantic_tokens());
    }
}

#[test]
fn every_python_input_matches_textmate_or_its_reviewed_differences() {
    let mut report = String::new();
    for case in fixtures::cases(Upstream::TextMate) {
        let name = &case.name;
        let source = &case.source;
        let zed =
            tokenize_with_syntax(&mut Python, source, Mode::Combined, SyntaxMode::Zed).unwrap();
        let vscode =
            tokenize_with_syntax(&mut Python, source, Mode::Combined, SyntaxMode::Vscode).unwrap();
        assert_eq!(zed.semantic_tokens(), vscode.semantic_tokens(), "{name}");
        for encoding in [PositionEncoding::Utf8, PositionEncoding::Utf16] {
            assert_eq!(
                encode_semantic_tokens(&zed, encoding),
                encode_semantic_tokens(&vscode, encoding),
                "{name}"
            );
        }
        check_header(name, source, &case.snapshot);
        let runs = lumink_test_support::textmate::parse(source, &case.snapshot)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        let differences = lumink_test_support::textmate::differences(&vscode, &runs);
        if differences.is_empty() {
            continue;
        }
        assert!(
            !name.starts_with("syntax/"),
            "{name}: focused TextMate inputs require exact scope stacks: {:?}",
            differences[0]
        );
        writeln!(report, "[{name}]").unwrap();
        for diff in differences {
            writeln!(
                report,
                "{}\t{}\t{}\t{}",
                diff.range.start,
                diff.range.end,
                diff.expected.join(" "),
                diff.actual.to_vec().join(" ")
            )
            .unwrap();
        }
    }
    fixtures::difference_settings()
        .bind(|| insta::assert_snapshot!("textmate-differences", report));
}

#[test]
fn both_syntaxes_keep_the_existing_combined_only_contract() {
    assert_eq!(Python.metadata().modes, [Mode::SyntaxOnly, Mode::Combined]);
    assert!(matches!(
        Python.collect_tokens("", Mode::SemanticOnly),
        Err(PythonError::UnsupportedMode)
    ));
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        assert!(matches!(
            tokenize_with_syntax(&mut Python, "", Mode::SemanticOnly, syntax),
            Err(TokenizeError::Invalid(InvalidOutput::UnsupportedMode(
                Mode::SemanticOnly
            )))
        ));
        let empty = tokenize_with_syntax(&mut Python, "", Mode::Combined, syntax).unwrap();
        assert!(empty.semantic_tokens().is_empty());
    }
}

#[test]
fn every_character_prefix_preserves_original_coordinates_and_semantics() {
    for source in [
        "outer[inner[x]]",
        "f(g(x))",
        "factory()(g(x))",
        "def fn(x=g(x)) -> tuple[tuple[int]]: pass",
        "(obj.attr)[value]",
        "lambda x=(lambda y: f(y)): x",
        "lambda x=lambda y: y: x",
        include_str!("../inputs/syntax/definitions.py"),
        include_str!("../inputs/syntax/strings.py"),
        include_str!("../inputs/syntax/unicode.py"),
        "def f(:\n  value = {\nclass Incomplete(\ntext = f\"{value!r:\"",
    ] {
        for end in source
            .char_indices()
            .map(|(offset, _)| offset)
            .chain([source.len()])
        {
            let prefix = &source[..end];
            let zed =
                tokenize_with_syntax(&mut Python, prefix, Mode::Combined, SyntaxMode::Zed).unwrap();
            let vscode =
                tokenize_with_syntax(&mut Python, prefix, Mode::Combined, SyntaxMode::Vscode)
                    .unwrap();
            assert_eq!(
                vscode.semantic_tokens(),
                zed.semantic_tokens(),
                "prefix ending at {end}"
            );
            for encoding in [PositionEncoding::Utf8, PositionEncoding::Utf16] {
                assert_eq!(
                    encode_semantic_tokens(&vscode, encoding),
                    encode_semantic_tokens(&zed, encoding)
                );
            }
            let mut covered = vec![false; prefix.len()];
            for (range, scopes) in vscode.vscode_syntax().unwrap().runs() {
                assert_eq!(scopes.iter_rev().last(), Some("source.python"));
                let text = &prefix[range.start as usize..range.end as usize];
                assert!(!text.contains(['\r', '\n']));
                covered[range.start as usize..range.end as usize].fill(true);
            }
            for (offset, byte) in prefix.bytes().enumerate() {
                assert_eq!(covered[offset], !matches!(byte, b'\r' | b'\n'));
            }
        }
    }
}

#[test]
fn truncated_calls_and_subscripts_keep_the_outer_arguments_open() {
    for (source, outer, arguments) in [
        (
            "f(g(x)",
            "meta.function-call.python",
            "meta.function-call.arguments.python",
        ),
        (
            "factory()(g(x)",
            "meta.function-call.python",
            "meta.function-call.arguments.python",
        ),
        (
            "outer[inner[x]",
            "meta.item-access.python",
            "meta.item-access.arguments.python",
        ),
    ] {
        let document =
            tokenize_with_syntax(&mut Python, source, Mode::SyntaxOnly, SyntaxMode::Vscode)
                .unwrap();
        let (range, scopes) = document.vscode_syntax().unwrap().runs().last().unwrap();
        assert_eq!(range, (source.len() as u32 - 1..source.len() as u32).into());
        assert_eq!(
            scopes.to_vec(),
            [
                "source.python",
                outer,
                arguments,
                outer,
                "punctuation.definition.arguments.end.python"
            ],
            "{source}"
        );
    }
}

#[test]
fn subscripts_open_on_the_bracket_after_a_parenthesized_receiver() {
    let source = "(obj.attr)[key]";
    let document =
        tokenize_with_syntax(&mut Python, source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap();
    let delimiters: Vec<_> = document
        .vscode_syntax()
        .unwrap()
        .runs()
        .filter(|(_, scopes)| scopes.contains("punctuation.definition.arguments.begin.python"))
        .map(|(range, _)| &source[range.start as usize..range.end as usize])
        .collect();
    assert_eq!(delimiters, ["["]);
}

#[test]
fn decorated_calls_and_comment_tags_follow_source_order() {
    let source = concat!(
        "@wrap(x=f(), *args())\n",
        "def get(v: T[K] = g()):\n",
        "    return obj()[v].fmt(f'{h(v)!r:>{v}}') # TODO 茶BUG FIXME _XXX NOTE\n",
    );
    let document =
        tokenize_with_syntax(&mut Python, source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap();
    let tags: Vec<_> = document
        .vscode_syntax()
        .unwrap()
        .runs()
        .filter(|(_, scopes)| scopes.contains("keyword.codetag.notation.python"))
        .map(|(range, _)| &source[range.start as usize..range.end as usize])
        .collect();
    assert_eq!(tags, ["TODO", "FIXME", "NOTE"]);
}
