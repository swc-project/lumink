use std::{convert::Infallible, fmt::Write};

use super::fixtures::{self, Upstream};
use lumink_core::{
    ByteRange, Capture, CaptureId, Language, LanguageMetadata, Legend, Mode, SemanticToken, Style,
    Theme, TokenStreams, compose, tokenize,
};
use lumink_language_python::Python;

use lumink_test_support::palette;

const SOURCE: &str = include_str!("../inputs/zed/fixture.py");

struct Reference {
    metadata: &'static LanguageMetadata,
    captures: Vec<Capture>,
    semantic: Vec<SemanticToken>,
}

impl Language for Reference {
    type Error = Infallible;

    fn metadata(&self) -> &'static LanguageMetadata {
        self.metadata
    }

    fn collect_tokens(&mut self, _: &str, mode: Mode) -> Result<TokenStreams, Self::Error> {
        assert_eq!(mode, Mode::Combined);
        Ok(TokenStreams::Zed {
            captures: self.captures.clone(),
            semantic: self.semantic.clone(),
        })
    }
}

fn reference(reference: &str, semantic: Vec<SemanticToken>) -> Reference {
    let mut names = Vec::new();
    let mut rows = Vec::new();
    for line in reference.lines().filter(|line| !line.starts_with('#')) {
        let mut columns = line.split('\t');
        let start: u32 = columns.next().unwrap().parse().unwrap();
        let end: u32 = columns.next().unwrap().parse().unwrap();
        let _pattern: u32 = columns.next().unwrap().parse().unwrap();
        let name = columns.next().unwrap();
        assert!(columns.next().is_none());
        rows.push((ByteRange { start, end }, name));
        names.push(name);
    }
    names.sort_unstable();
    names.dedup();
    // LanguageMetadata owns a static capture vocabulary. Intern only the unique names.
    let names: Vec<&'static str> = names
        .into_iter()
        .map(|name| &*name.to_owned().leak())
        .collect();
    let names = names.leak();
    let actual = Python.metadata();
    let metadata = Box::leak(Box::new(LanguageMetadata {
        language: actual.language,
        capture_names: names,
        legend: Legend {
            token_types: actual.legend.token_types,
            token_modifiers: actual.legend.token_modifiers,
        },
        modes: &[Mode::Combined],
        semantic_fallbacks: actual.semantic_fallbacks,
    }));
    let captures = rows
        .into_iter()
        .map(|(range, name)| Capture {
            range,
            kind: CaptureId(names.binary_search(&name).unwrap() as u32),
        })
        .collect();
    Reference {
        metadata,
        captures,
        semantic,
    }
}

fn theme() -> Theme<'static> {
    Theme {
        document_style: palette::style("base").into(),
        styles: palette::SYNTAX_KEYS
            .iter()
            .map(|&name| (name, palette::style(name).into()))
            .collect(),
        ..Theme::default()
    }
}

fn role(style: Style) -> &'static str {
    if style == palette::style("base") {
        return "base";
    }
    palette::SYNTAX_KEYS
        .iter()
        .copied()
        .find(|name| palette::style(name) == style)
        .unwrap()
}

fn differences(source: &str, reference_tsv: &str) -> (String, usize) {
    let document = tokenize(&mut Python, source, Mode::Combined).unwrap();
    let semantic = document.semantic_tokens().to_vec();
    let mut reference = reference(reference_tsv, semantic.clone());
    let zed = tokenize(&mut reference, source, Mode::Combined).unwrap();
    assert_eq!(zed.semantic_tokens(), semantic);
    let theme = theme();
    let mut expected = vec![theme.base_style(); source.len()];
    let mut actual = expected.clone();
    for span in compose(&zed, &theme).unwrap() {
        expected[span.range].fill(span.style);
    }
    for span in compose(&document, &theme).unwrap() {
        actual[span.range].fill(span.style);
    }
    reference.semantic.clear();
    let syntax_only = tokenize(&mut reference, source, Mode::Combined).unwrap();
    let mut before = vec![theme.base_style(); source.len()];
    for span in compose(&syntax_only, &theme).unwrap() {
        before[span.range].fill(span.style);
    }
    let changed = before
        .iter()
        .zip(&expected)
        .filter(|(left, right)| left != right)
        .count();
    let mut differences = String::new();
    let mut start = 0;
    while start < source.len() {
        if expected[start] == actual[start] {
            start += 1;
            continue;
        }
        let mut end = start + 1;
        while end < source.len() && expected[end] == expected[start] && actual[end] == actual[start]
        {
            end += 1;
        }
        differences.push_str(&format!(
            "{start}\t{end}\t{}\t{}\t{:?}\n",
            role(expected[start]),
            role(actual[start]),
            &source[start..end]
        ));
        start = end;
    }
    (differences, changed)
}

#[test]
fn zed_capture_styles_match_or_have_reviewed_differences() {
    let mut report = String::new();
    for case in fixtures::cases(Upstream::Zed) {
        let hash = case
            .snapshot
            .lines()
            .nth(1)
            .and_then(|line| line.strip_prefix("# source sha256: "));
        assert_eq!(
            hash,
            Some(fixtures::source_hash(&case.source).as_str()),
            "{}",
            case.name
        );
        let (diff, overlay_bytes) = differences(&case.source, &case.snapshot);
        // These inputs specifically exercise the shared semantic overlay.
        if matches!(
            case.name.as_str(),
            "fixture.py" | "typing.pyi" | "contexts.py"
        ) {
            assert!(
                overlay_bytes > 0,
                "{}: no visible semantic overlay",
                case.name
            );
        }
        if case.name == "fixture.py" {
            assert!(diff.is_empty(), "fixture.py: {diff}");
        }
        if !diff.is_empty() {
            writeln!(report, "[{}]", case.name).unwrap();
            report.push_str(&diff);
        }
    }
    fixtures::difference_settings().bind(|| insta::assert_snapshot!("zed-differences", report));
}

#[test]
fn syntax_keeps_string_and_pattern_boundaries() {
    let document = tokenize(&mut Python, SOURCE, Mode::Combined).unwrap();
    let captures = document.captures().unwrap();
    let names = document.metadata().capture_names;
    let at = |start: usize, end: usize, name: &str| {
        captures.iter().any(|capture| {
            capture.range == (start as u32..end as u32).into()
                && names[capture.kind.0 as usize] == name
        })
    };

    let line_escape = SOURCE.find(r"\n").unwrap();
    assert!(at(line_escape, line_escape + 2, "string.escape"));
    let raw = SOURCE.find(r#"r"literal\n""#).unwrap();
    let raw_escape = raw + r#"r"literal"#.len();
    assert!(!at(raw_escape, raw_escape + 2, "string.escape"));

    let conversion = SOURCE.find("!r:>8").unwrap() + 1;
    assert!(!at(conversion, conversion + 1, "variable"));
    assert!(captures.iter().any(|capture| {
        capture.range.start as usize <= conversion
            && capture.range.end as usize > conversion
            && names[capture.kind.0 as usize] == "string"
    }));
    let wildcard = SOURCE.find("case _:").unwrap() + "case ".len();
    assert!(!at(wildcard, wildcard + 1, "variable"));
}

#[test]
fn unstyled_specialized_capture_keeps_variable_fallback() {
    let source = "unknown.member\n";
    let document = tokenize(&mut Python, source, Mode::Combined).unwrap();
    let theme = Theme {
        document_style: palette::style("base").into(),
        styles: [("variable", palette::style("variable"))]
            .into_iter()
            .map(|(name, style)| (name, style.into()))
            .collect(),
        ..Theme::default()
    };
    let position = source.find("member").unwrap();
    let span = compose(&document, &theme)
        .unwrap()
        .into_iter()
        .find(|span| span.range.contains(&position))
        .unwrap();
    assert_eq!(span.style, palette::style("variable"));
}

#[test]
fn call_syntax_does_not_replace_known_parameter_semantics() {
    let source = "def invoke(callback):\n    callback()\n    unresolved()\n";
    let document = tokenize(&mut Python, source, Mode::Combined).unwrap();
    let spans = compose(&document, &theme()).unwrap();
    let role_at = |position: usize| {
        role(
            spans
                .iter()
                .find(|span| span.range.contains(&position))
                .unwrap()
                .style,
        )
    };
    assert_eq!(
        role_at(source.find("callback()").unwrap()),
        "variable.parameter"
    );
    assert_eq!(role_at(source.find("unresolved()").unwrap()), "function");
}

#[test]
fn incomplete_syntax_keeps_valid_deterministic_byte_ranges() {
    let source = "def broken(\n    value = f\"unterminated {value}\n# retained\n";
    let first = tokenize(&mut Python, source, Mode::Combined).unwrap();
    let second = tokenize(&mut Python, source, Mode::Combined).unwrap();
    assert_eq!(first.captures(), second.captures());
    assert_eq!(first.semantic_tokens(), second.semantic_tokens());
    assert!(first.captures().unwrap().iter().any(|capture| {
        first.metadata().capture_names[capture.kind.0 as usize] == "comment"
            && source.get(capture.range.start as usize..capture.range.end as usize)
                == Some("# retained")
    }));
}
