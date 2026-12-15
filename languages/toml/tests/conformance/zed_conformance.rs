use crate::support;

use std::convert::Infallible;
use std::path::Path;

use lumink_core::{
    Capture, CaptureId, Language, LanguageMetadata, Mode, SemanticToken, TokenStreams, compose,
    tokenize,
};
use lumink_language_toml::Toml;
use serde_json::Value;

use crate::diagnostic;

struct ZedReference {
    captures: Vec<Capture>,
    semantic: Vec<SemanticToken>,
}

impl Language for ZedReference {
    type Error = Infallible;

    fn metadata(&self) -> &'static LanguageMetadata {
        Toml.metadata()
    }

    fn collect_tokens(&mut self, _: &str, _: Mode) -> Result<TokenStreams, Self::Error> {
        Ok(TokenStreams::Zed {
            captures: self.captures.clone(),
            semantic: self.semantic.clone(),
        })
    }
}

#[test]
fn pinned_zed_captures_and_composed_styles_match_with_the_same_tombi_tokens() {
    for input in lumink_test_support::fixtures::inputs(env!("CARGO_MANIFEST_DIR"), "", &["toml"]) {
        let path = Path::new(&input.name);
        let source = input.source.as_str();
        let record: Value = serde_json::from_str(&input.read("zed", "json")).unwrap();
        assert_eq!(
            record["source_sha256"],
            lumink_test_support::fixtures::sha256(source)
        );
        let captures = record["captures"]
            .as_array()
            .unwrap()
            .iter()
            .map(|capture| {
                let name = capture["capture"].as_str().unwrap();
                let index = Toml
                    .metadata()
                    .capture_names
                    .iter()
                    .position(|&candidate| candidate == name)
                    .unwrap();
                Capture {
                    range: (capture["start"].as_u64().unwrap() as u32
                        ..capture["end"].as_u64().unwrap() as u32)
                        .into(),
                    kind: CaptureId(index as u32),
                }
            })
            .collect();
        let semantic =
            support::oracle_tokens(source, &input.snapshot("tombi", "json"), Toml.metadata());
        let expected = tokenize(
            &mut ZedReference { captures, semantic },
            source,
            Mode::Combined,
        )
        .unwrap();
        let actual = tokenize(&mut Toml, source, Mode::Combined).unwrap();
        let actual_captures = actual.captures().unwrap();
        let expected_captures = expected.captures().unwrap();
        if path.file_stem().unwrap() == "legacy-line-endings" {
            // Lone CR is invalid TOML. Zed's recovery also treats `four` inside
            // the multiline string as a property. Keep the upstream capture
            // intact and snapshot the reviewed native-parser improvement.
            let capture = |range, name| Capture {
                range,
                kind: CaptureId(
                    Toml.metadata()
                        .capture_names
                        .iter()
                        .position(|&candidate| candidate == name)
                        .unwrap() as u32,
                ),
            };
            let reviewed = [
                capture((0..5).into(), "property"),
                capture((6..7).into(), "operator"),
                capture((8..38).into(), "string"),
            ];
            assert_eq!(actual_captures, reviewed);
            let mut upstream = reviewed.to_vec();
            upstream.push(capture((31..35).into(), "property"));
            assert_eq!(expected_captures, upstream);
            assert_eq!(record["parse_has_errors"], true);
        } else {
            assert_eq!(
                actual_captures.len(),
                expected_captures.len(),
                "{}: raw capture count",
                path.display()
            );
            for (index, (actual, expected)) in
                actual_captures.iter().zip(expected_captures).enumerate()
            {
                assert_eq!(actual, expected, "{}: raw capture {index}", path.display());
            }
        }
        for with_semantic_rules in [false, true] {
            let theme = diagnostic::theme(with_semantic_rules);
            assert_eq!(
                compose(&actual, &theme).unwrap(),
                compose(&expected, &theme).unwrap(),
                "{}: semantic rules={with_semantic_rules}",
                path.display()
            );
        }
    }
}
