use std::{convert::Infallible, fmt::Debug, fmt::Write, fs, path::Path};

use lumink_core::{
    Capture, CaptureId, Highlighter, Language, LanguageMetadata, Mode, Style, SyntaxMode, Theme,
    TokenStreams, compose, tokenize, tokenize_with_syntax,
};
use lumink_language_typescript::TypeScript;
use lumink_theme_compiler::ThemeSource;
use serde_json::Value;

use crate::support::{assert_lsp, sha256};
use lumink_test_support::palette;

fn modern_cases() -> Vec<String> {
    lumink_test_support::fixtures::inputs(env!("CARGO_MANIFEST_DIR"), "modern", &["ts"])
        .into_iter()
        .map(|input| {
            Path::new(&input.name)
                .file_stem()
                .unwrap()
                .to_str()
                .unwrap()
                .to_owned()
        })
        .collect()
}

fn fixture(name: &str, extension: &str) -> String {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let (folder, suffix) = match extension {
        "ts" => ("inputs", ""),
        "tsgo.json" => ("snapshots/tsgo", ".json"),
        "zed.json" => ("snapshots/zed", ".json"),
        "vscode.tsv" => ("snapshots/textmate", ".tsv"),
        "colors.tsv" => ("snapshots/textmate-colors", ".tsv"),
        _ => panic!("unknown reference format {extension}"),
    };
    fs::read_to_string(
        tests
            .join(folder)
            .join("modern")
            .join(format!("{name}.ts{suffix}")),
    )
    .unwrap()
}

#[test]
fn modern_syntax_matches_complete_native_semantic_responses() {
    for name in modern_cases() {
        let name = name.as_str();
        assert_lsp(
            TypeScript::without_builtins(),
            &fixture(name, "ts"),
            &fixture(name, "tsgo.json"),
        );
    }
}

pub(super) struct Reference {
    metadata: &'static LanguageMetadata,
    tokens: Option<TokenStreams>,
}

impl Reference {
    pub(super) fn new(record: &Value, semantic: Vec<lumink_core::SemanticToken>) -> Self {
        use std::sync::OnceLock;
        // The Language trait borrows static names. All cases use the same pinned query.
        static NAMES: OnceLock<Vec<String>> = OnceLock::new();
        static SLICES: OnceLock<Vec<&str>> = OnceLock::new();
        static METADATA: OnceLock<LanguageMetadata> = OnceLock::new();
        let vocabulary = &record["capture_names"];
        let names = NAMES.get_or_init(|| serde_json::from_value(vocabulary.clone()).unwrap());
        assert_eq!(vocabulary, &serde_json::json!(names));
        let metadata = METADATA.get_or_init(|| {
            let native = TypeScript::default().metadata();
            LanguageMetadata {
                language: native.language,
                capture_names: SLICES.get_or_init(|| names.iter().map(String::as_str).collect()),
                legend: lumink_core::Legend {
                    token_types: native.legend.token_types,
                    token_modifiers: native.legend.token_modifiers,
                },
                modes: native.modes,
                semantic_fallbacks: native.semantic_fallbacks,
            }
        });
        let captures = record["captures"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let kind = usize::try_from(row["capture_id"].as_u64().unwrap()).unwrap();
                assert_eq!(row["sequence"], i);
                assert_eq!(row["capture"], metadata.capture_names[kind]);
                Capture {
                    range: (u32::try_from(row["start"].as_u64().unwrap()).unwrap()
                        ..u32::try_from(row["end"].as_u64().unwrap()).unwrap())
                        .into(),
                    kind: CaptureId(u32::try_from(kind).unwrap()),
                }
            })
            .collect();
        Self {
            metadata,
            tokens: Some(TokenStreams::Zed { captures, semantic }),
        }
    }
}

impl Language for Reference {
    type Error = Infallible;

    fn metadata(&self) -> &'static LanguageMetadata {
        self.metadata
    }

    fn collect_tokens(&mut self, _: &str, _: Mode) -> Result<TokenStreams, Self::Error> {
        Ok(self.tokens.take().unwrap())
    }
}

fn differences<T: Debug + Eq>(source: &str, expected: &[T], actual: &[T]) -> String {
    assert_eq!(expected.len(), source.len());
    assert_eq!(actual.len(), source.len());
    let mut output = String::new();
    let mut start = 0;
    while start < source.len() {
        let mut end = start + 1;
        while end < source.len() && expected[end] == expected[start] && actual[end] == actual[start]
        {
            end += 1;
        }
        if expected[start] != actual[start] {
            writeln!(
                output,
                "{start}..{end} {:?}\n  reference: {:?}\n  native:    {:?}",
                &source[start..end],
                expected[start],
                actual[start]
            )
            .unwrap();
        }
        start = end;
    }
    output
}

#[test]
fn zed_with_the_same_semantics_records_complete_composed_differences() {
    let theme = Theme {
        document_style: palette::style("base").into(),
        styles: palette::SYNTAX_KEYS
            .iter()
            .map(|&name| (name, palette::style(name).into()))
            .collect(),
        ..Theme::default()
    };
    for name in modern_cases() {
        let name = name.as_str();
        let source = fixture(name, "ts");
        assert_lsp(
            TypeScript::without_builtins(),
            &source,
            &fixture(name, "tsgo.json"),
        );
        let record: Value = serde_json::from_str(&fixture(name, "zed.json")).unwrap();
        assert_eq!(record["source_sha256"], sha256(&source));
        assert_eq!(record["parse_has_errors"], name == "accessors");
        let tokens = serde_json::from_str(&fixture(name, "tsgo.json")).unwrap();
        let semantic = lumink_test_support::lsp::decode(
            &source,
            &tokens,
            TypeScript::default().metadata(),
            lumink_test_support::lsp::Lengths::SingleLine,
        )
        .tokens;
        let reference = tokenize(
            &mut Reference::new(&record, semantic),
            &source,
            Mode::Combined,
        )
        .unwrap();
        let native =
            tokenize(&mut TypeScript::without_builtins(), &source, Mode::Combined).unwrap();
        let roles = |document| {
            compose(document, &theme)
                .unwrap()
                .into_iter()
                .flat_map(|span| {
                    let role = if span.style == theme.base_style() {
                        "base"
                    } else {
                        palette::SYNTAX_KEYS
                            .iter()
                            .copied()
                            .find(|name| palette::style(name) == span.style)
                            .unwrap()
                    };
                    std::iter::repeat_n(role, span.range.len())
                })
                .collect::<Vec<_>>()
        };
        let delta = differences(&source, &roles(&reference), &roles(&native));
        if matches!(name, "satisfies" | "using") {
            assert!(delta.is_empty(), "{name}: {delta}");
        } else {
            lumink_test_support::assert_snapshot!(format!("{name}_zed_colors"), delta);
        }
    }
}

#[test]
fn full_textmate_stacks_keep_all_context_differences_visible() {
    for name in modern_cases() {
        let name = name.as_str();
        let source = fixture(name, "ts");
        let reference = fixture(name, "vscode.tsv");
        let runs = lumink_test_support::textmate::parse(&source, &reference).unwrap();
        let document = tokenize_with_syntax(
            &mut TypeScript::without_builtins(),
            &source,
            Mode::Combined,
            SyntaxMode::Vscode,
        )
        .unwrap();
        let mut delta = String::new();
        for diff in lumink_test_support::textmate::differences(&document, &runs) {
            let range = diff.range;
            writeln!(
                delta,
                "{}..{} {:?}\n  reference: {:?}\n  native:    {:?}",
                range.start,
                range.end,
                &source[range.clone()],
                Some(diff.expected),
                Some(diff.actual),
            )
            .unwrap();
        }
        if name == "satisfies" {
            assert!(delta.is_empty(), "{delta}");
        } else {
            lumink_test_support::assert_snapshot!(format!("{name}_textmate_stacks"), delta);
        }
    }
}

fn color(value: &str) -> Option<[u8; 4]> {
    if value == "-" {
        return None;
    }
    let bytes = u32::from_str_radix(value.strip_prefix('#').unwrap(), 16)
        .unwrap()
        .to_be_bytes();
    Some([bytes[1], bytes[2], bytes[3], 255])
}

fn flag(value: &str) -> Option<bool> {
    match value {
        "true" => Some(true),
        "false" => Some(false),
        "-" => None,
        _ => panic!("invalid style flag"),
    }
}

#[test]
fn distinct_textmate_colors_and_all_six_semantic_fields_match_reference_styles() {
    let binary = ThemeSource::from_json(include_bytes!("../inputs/themes/diagnostic-theme.json"))
        .unwrap()
        .compile()
        .unwrap();
    let theme = Theme::from_bytes(&binary).unwrap();
    let mut highlighter =
        Highlighter::with_mode(TypeScript::without_builtins(), &theme, Mode::Combined).unwrap();
    for name in modern_cases() {
        let name = name.as_str();
        let source = fixture(name, "ts");
        let mut expected = Vec::new();
        for row in fixture(name, "colors.tsv").lines() {
            let fields: Vec<_> = row.split('\t').collect();
            assert_eq!(fields.len(), 8);
            let start: usize = fields[0].parse().unwrap();
            let end: usize = fields[1].parse().unwrap();
            assert_eq!(start, expected.len());
            assert!(end > start);
            expected.resize(
                end,
                Style {
                    foreground: color(fields[2]),
                    background: color(fields[3]),
                    bold: flag(fields[4]),
                    italic: flag(fields[5]),
                    underline: flag(fields[6]),
                    strikethrough: flag(fields[7]),
                },
            );
        }
        let document = highlighter.highlight_document(&source).unwrap();
        let actual = document
            .styled()
            .spans()
            .iter()
            .flat_map(|span| std::iter::repeat_n(span.style, span.range.len()))
            .collect::<Vec<_>>();
        let delta = differences(&source, &expected, &actual);
        assert!(delta.is_empty(), "{name}: {delta}");
    }
}
