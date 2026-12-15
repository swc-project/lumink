use std::convert::Infallible;
use std::fmt::Write;

use lumink_core::{
    ByteRange, Capture, CaptureId, Language, LanguageMetadata, Mode, Style, Theme, TokenStreams,
    compose, tokenize,
};
use lumink_language_php::Php;

// Independent diagnostic palette: every upstream role has a distinct color.
const ROLES: &[&str] = &[
    "base",
    "attribute",
    "comment",
    "constant",
    "constant.builtin",
    "constructor",
    "function",
    "function.builtin",
    "function.method",
    "keyword",
    "number",
    "operator",
    "property",
    "punctuation.bracket",
    "punctuation.bracket.html",
    "punctuation.delimiter.html",
    "string",
    "tag",
    "tag.doctype",
    "type",
    "type.builtin",
    "variable",
    "variable.builtin",
    "variable.parameter",
];

fn style(index: usize) -> Style {
    Style {
        foreground: Some([index.try_into().unwrap(), 0, 0, 255]),
        ..Style::default()
    }
}

struct Reference(Vec<Capture>);
impl Language for Reference {
    type Error = Infallible;
    fn metadata(&self) -> &'static LanguageMetadata {
        Php.metadata()
    }
    fn collect_tokens(&mut self, _: &str, _: Mode) -> Result<TokenStreams, Self::Error> {
        Ok(TokenStreams::Zed {
            captures: std::mem::take(&mut self.0),
            semantic: Vec::new(),
        })
    }
}

fn compare_tokens(source: &str, captures: Vec<Capture>, snapshot: Option<&str>) {
    let expected = tokenize(&mut Reference(captures), source, Mode::Combined).unwrap();
    let actual = tokenize(&mut Php, source, Mode::Combined).unwrap();
    assert!(actual.semantic_tokens().is_empty());
    let theme = Theme {
        document_style: style(0).into(),
        styles: ROLES
            .iter()
            .enumerate()
            .skip(1)
            .map(|(index, name)| (*name, style(index).into()))
            .collect(),
        ..Theme::default()
    };
    let roles = |document| {
        let mut bytes = vec![0; source.len()];
        for span in compose(document, &theme).unwrap() {
            bytes[span.range].fill(span.style.foreground.unwrap()[0] as usize);
        }
        bytes
    };
    let actual = roles(&actual);
    let expected = roles(&expected);
    let mut differences = String::new();
    let mut start = 0;
    while start < source.len() {
        let mut end = start + 1;
        while end < source.len() && actual[end] == actual[start] && expected[end] == expected[start]
        {
            end += 1;
        }
        if actual[start] != expected[start] {
            writeln!(
                differences,
                "{start}..{end} {} → {} {:?}",
                ROLES[expected[start]],
                ROLES[actual[start]],
                &source[start..end]
            )
            .unwrap();
        }
        start = end;
    }
    if let Some(snapshot) = snapshot {
        lumink_test_support::assert_snapshot!(snapshot, differences);
    } else {
        assert!(differences.is_empty(), "{differences}");
    }
}

#[test]
fn compares_the_host_layer_and_checks_all_injection_ranges() {
    for input in lumink_test_support::fixtures::inputs(env!("CARGO_MANIFEST_DIR"), "", &["php"]) {
        let reference: serde_json::Value =
            serde_json::from_str(&input.read("zed", "json")).unwrap();
        assert_eq!(
            reference["source_sha256"],
            lumink_test_support::fixtures::sha256(&input.source)
        );
        let layers = reference["layers"].as_array().unwrap();
        assert!(layers.iter().all(|layer| layer["parse_error"] == false));
        let mut captures = Vec::new();
        for row in reference["captures"].as_array().unwrap() {
            let start = u32::try_from(row["start"].as_u64().unwrap()).unwrap();
            let end = u32::try_from(row["end"].as_u64().unwrap()).unwrap();
            assert!(input.source.get(start as usize..end as usize).is_some());
            if row["language"] != "php" || row["depth"] != 0 {
                continue;
            }
            let name = row["capture"].as_str().unwrap();
            let kind = Php
                .metadata()
                .capture_names
                .iter()
                .position(|role| *role == name)
                .unwrap();
            captures.push(Capture {
                range: ByteRange { start, end },
                kind: CaptureId(kind.try_into().unwrap()),
            });
        }
        assert_eq!(layers[0]["capture_count"], captures.len());
        let name = input.name.trim_end_matches(".php");
        let snapshot = format!("{name}_zed_differences");
        compare_tokens(
            &input.source,
            captures,
            (name != "syntax").then_some(snapshot.as_str()),
        );
    }
}
