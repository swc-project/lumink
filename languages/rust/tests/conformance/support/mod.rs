use std::convert::Infallible;
use std::sync::OnceLock;

use lumink_core::{
    Capture, CaptureId, Language, LanguageMetadata, Legend, Mode, SemanticToken, Style, Theme,
    TokenStreams, compose, tokenize,
};
use lumink_language_rust::Rust;
use serde_json::Value;

pub use lumink_test_support::palette;

pub const EXTRA_KEYS: &[&str] = &[
    "attribute",
    "comment.doc",
    "constant",
    "function.definition",
    "function.special",
    "function.special.definition",
    "lifetime",
    "punctuation",
    "string.special",
    "text.literal",
    "decorator",
];

pub fn style(role: &str) -> Style {
    if role == "base" || palette::SYNTAX_KEYS.contains(&role) {
        return palette::style(role);
    }
    let index = EXTRA_KEYS.iter().position(|key| *key == role).unwrap();
    Style {
        foreground: Some([(palette::SYNTAX_KEYS.len() + 2 + index) as u8, 0, 0, 255]),
        ..Style::default()
    }
}

pub fn theme() -> Theme<'static> {
    Theme {
        document_style: style("base").into(),
        styles: palette::SYNTAX_KEYS
            .iter()
            .chain(EXTRA_KEYS)
            .map(|name| (*name, style(name).into()))
            .collect(),
        ..Theme::default()
    }
}

pub fn role(value: Style) -> &'static str {
    std::iter::once("base")
        .chain(palette::SYNTAX_KEYS.iter().copied())
        .chain(EXTRA_KEYS.iter().copied())
        .find(|name| style(name).foreground == value.foreground)
        .unwrap()
}

pub fn byte_styles(document: &lumink_core::TokenizedDocument<'_>, theme: &Theme<'_>) -> Vec<Style> {
    compose(document, theme)
        .unwrap()
        .into_iter()
        .flat_map(|span| std::iter::repeat_n(span.style, span.range.len()))
        .collect()
}

const ZED_CAPTURES: &[&str] = &[
    "variable",
    "type",
    "type.builtin",
    "variable.special",
    "property",
    "type.interface",
    "function",
    "function.method",
    "function.definition",
    "function.special",
    "function.special.definition",
    "constant",
    "punctuation.bracket",
    "punctuation.delimiter",
    "punctuation.special",
    "keyword",
    "keyword.control",
    "string",
    "string.escape",
    "number",
    "boolean",
    "comment",
    "comment.doc",
    "operator",
    "lifetime",
    "variable.parameter",
    "attribute",
    "none",
];

fn zed_metadata() -> &'static LanguageMetadata {
    static METADATA: OnceLock<LanguageMetadata> = OnceLock::new();
    METADATA.get_or_init(|| {
        let native = Rust.metadata();
        LanguageMetadata {
            capture_names: ZED_CAPTURES,
            legend: Legend {
                token_types: native.legend.token_types,
                token_modifiers: native.legend.token_modifiers,
            },
            // Isolate syntax differences. The semantic output has its own snapshots.
            ..*native
        }
    })
}

pub struct RecordedLanguage {
    pub metadata: &'static LanguageMetadata,
    pub captures: Vec<Capture>,
    pub semantic: Vec<SemanticToken>,
}

impl Language for RecordedLanguage {
    type Error = Infallible;

    fn metadata(&self) -> &'static LanguageMetadata {
        self.metadata
    }

    fn collect_tokens(&mut self, _: &str, mode: Mode) -> Result<TokenStreams, Self::Error> {
        let semantic = if mode == Mode::SyntaxOnly {
            Vec::new()
        } else {
            std::mem::take(&mut self.semantic)
        };
        Ok(match mode {
            Mode::SyntaxOnly | Mode::Combined => TokenStreams::Zed {
                captures: std::mem::take(&mut self.captures),
                semantic,
            },
            Mode::SemanticOnly => TokenStreams::SemanticOnly { semantic },
        })
    }
}

fn zed_language(reference: &str, semantic: Vec<SemanticToken>) -> RecordedLanguage {
    let reference: Value = serde_json::from_str(reference).unwrap();
    assert_eq!(
        reference["capture_names"]
            .as_array()
            .unwrap()
            .iter()
            .map(|name| name.as_str().unwrap())
            .collect::<Vec<_>>(),
        ZED_CAPTURES
    );
    let captures = reference["captures"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .map(|(sequence, capture)| {
            assert_eq!(capture["sequence"].as_u64().unwrap() as usize, sequence);
            let kind = capture["capture_id"].as_u64().unwrap() as usize;
            assert_eq!(capture["capture"].as_str().unwrap(), ZED_CAPTURES[kind]);
            Capture {
                range: (capture["start"].as_u64().unwrap() as u32
                    ..capture["end"].as_u64().unwrap() as u32)
                    .into(),
                kind: CaptureId(kind as u32),
            }
        })
        .collect();
    RecordedLanguage {
        metadata: zed_metadata(),
        captures,
        semantic,
    }
}

pub fn difference_report(source: &str, native: &[Style], zed: &[Style]) -> String {
    assert_eq!(native.len(), source.len());
    assert_eq!(zed.len(), source.len());
    let differing = native.iter().zip(zed).filter(|(a, b)| a != b).count();
    let mut report = format!(
        "{} bytes; {} agree; {differing} differ\n",
        source.len(),
        source.len() - differing
    );
    let mut start = 0;
    while start < source.len() {
        if native[start] == zed[start] {
            start += 1;
            continue;
        }
        let mut end = start + 1;
        while end < source.len() && native[end] == native[start] && zed[end] == zed[start] {
            end += 1;
        }
        assert!(source.is_char_boundary(start) && source.is_char_boundary(end));
        report.push_str(&format!(
            "{start}..{end}\t{}\t{}\t{:?}\n",
            role(native[start]),
            role(zed[start]),
            &source[start..end]
        ));
        start = end;
    }
    report
}

pub fn compare(source: &str, zed_reference: &str) -> (String, String) {
    let theme = theme();
    let native = tokenize(&mut Rust, source, Mode::Combined).unwrap();
    let zed = tokenize(
        &mut zed_language(zed_reference, native.semantic_tokens().to_vec()),
        source,
        Mode::Combined,
    )
    .unwrap();
    let combined = difference_report(
        source,
        &byte_styles(&native, &theme),
        &byte_styles(&zed, &theme),
    );
    let syntax = tokenize(
        &mut RecordedLanguage {
            metadata: native.metadata(),
            captures: native.captures().unwrap().to_vec(),
            semantic: vec![],
        },
        source,
        Mode::Combined,
    )
    .unwrap();
    let zed_syntax = tokenize(
        &mut zed_language(zed_reference, vec![]),
        source,
        Mode::Combined,
    )
    .unwrap();
    let syntax_only = difference_report(
        source,
        &byte_styles(&syntax, &theme),
        &byte_styles(&zed_syntax, &theme),
    );
    (syntax_only, combined)
}
