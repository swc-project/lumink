use lumink_core::{
    ByteRange, Capture, CaptureId, Language, LanguageMetadata, Mode, Style, Theme, TokenStreams,
    compose, tokenize,
};
use lumink_language_graphql::Graphql;
use std::{convert::Infallible, fmt::Write};

struct Reference(Vec<Capture>);
impl Language for Reference {
    type Error = Infallible;
    fn metadata(&self) -> &'static LanguageMetadata {
        Graphql.metadata()
    }
    fn collect_tokens(&mut self, _: &str, _: Mode) -> Result<TokenStreams, Self::Error> {
        Ok(TokenStreams::Zed {
            captures: std::mem::take(&mut self.0),
            semantic: Vec::new(),
        })
    }
}

fn compare(source: &str, reference: &str, expected_error: bool) -> String {
    let evidence: serde_json::Value = serde_json::from_str(reference).unwrap();
    let errors = evidence
        .get("parse_has_errors")
        .unwrap_or(&evidence["tree_has_error"]);
    assert_eq!(errors, expected_error);
    let captures = evidence["captures"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let start = u32::try_from(row["start"].as_u64().unwrap()).unwrap();
            let end = u32::try_from(row["end"].as_u64().unwrap()).unwrap();
            assert_eq!(
                &source[start as usize..end as usize],
                row["text"].as_str().unwrap()
            );
            let kind = Graphql
                .metadata()
                .capture_names
                .iter()
                .position(|name| *name == row["capture"].as_str().unwrap())
                .unwrap();
            Capture {
                range: ByteRange { start, end },
                kind: CaptureId(kind.try_into().unwrap()),
            }
        })
        .collect();
    let style = |index: u8| Style {
        foreground: Some([index, 0, 0, 255]),
        ..Style::default()
    };
    let names = Graphql.metadata().capture_names;
    let theme = Theme {
        document_style: style(0).into(),
        styles: names
            .iter()
            .enumerate()
            .map(|(index, name)| (*name, style((index + 1).try_into().unwrap()).into()))
            .collect(),
        ..Theme::default()
    };
    let colors = |document| {
        let mut bytes = vec![0; source.len()];
        for span in compose(document, &theme).unwrap() {
            bytes[span.range].fill(span.style.foreground.unwrap()[0]);
        }
        bytes
    };
    let expected = tokenize(&mut Reference(captures), source, Mode::Combined).unwrap();
    let actual = tokenize(&mut Graphql, source, Mode::Combined).unwrap();
    assert!(actual.semantic_tokens().is_empty());
    let expected = colors(&expected);
    let actual = colors(&actual);
    let label = |color: u8| {
        if color == 0 {
            "base"
        } else {
            names[usize::from(color - 1)]
        }
    };
    let mut differences = String::new();
    let mut start = 0;
    while start < source.len() {
        let mut end = start + 1;
        while end < source.len() && expected[end] == expected[start] && actual[end] == actual[start]
        {
            end += 1;
        }
        if expected[start] != actual[start] {
            writeln!(
                differences,
                "{start}..{end} {} → {} {:?}",
                label(expected[start]),
                label(actual[start]),
                &source[start..end]
            )
            .unwrap();
        }
        start = end;
    }
    differences
}

#[test]
fn compares_every_input_to_the_zed_query() {
    for input in lumink_test_support::fixtures::inputs(env!("CARGO_MANIFEST_DIR"), "", &["graphql"])
    {
        let name = input.name.trim_end_matches(".graphql");
        let delta = compare(
            &input.source,
            &input.read("zed", "json"),
            matches!(name, "query" | "recovery" | "values"),
        );
        let snapshot = format!("{name}_zed_differences");
        if !delta.is_empty()
            || input
                .tests
                .join("snapshots/lumink")
                .join(format!("{snapshot}.snap"))
                .exists()
        {
            lumink_test_support::assert_snapshot!(snapshot, delta);
        }
    }
}
