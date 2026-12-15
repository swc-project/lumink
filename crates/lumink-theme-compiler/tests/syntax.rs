#![cfg(feature = "source")]

use std::convert::Infallible;

use lumink_core::{
    Capture, CaptureId, Language, LanguageMetadata, Legend, Mode, SemanticToken, Style, Theme,
    TokenStreams, TokenTypeId, tokenize,
};
use lumink_theme_compiler::ThemeSource;

const JS: LanguageMetadata = LanguageMetadata {
    language: "javascript",
    capture_names: &["variable"],
    legend: Legend {
        token_types: &["variable"],
        token_modifiers: &["readonly"],
    },
    modes: &[Mode::Combined, Mode::SemanticOnly],
    semantic_fallbacks: &[],
};
const TS: LanguageMetadata = LanguageMetadata {
    language: "typescript",
    ..JS
};

struct Variables(&'static LanguageMetadata);

impl Language for Variables {
    type Error = Infallible;
    fn metadata(&self) -> &'static LanguageMetadata {
        self.0
    }
    fn collect_tokens(&mut self, _: &str, mode: Mode) -> Result<TokenStreams, Self::Error> {
        // The three occurrences exercise capture alone, semantic fallback, and an explicit rule.
        let semantic = vec![
            SemanticToken {
                range: (6..11).into(),
                kind: TokenTypeId(0),
                modifiers: 0,
            },
            SemanticToken {
                range: (12..17).into(),
                kind: TokenTypeId(0),
                modifiers: 1,
            },
        ];
        Ok(match mode {
            Mode::SyntaxOnly | Mode::Combined => TokenStreams::Zed {
                captures: vec![Capture {
                    range: (0..5).into(),
                    kind: CaptureId(0),
                }],
                semantic,
            },
            Mode::SemanticOnly => TokenStreams::SemanticOnly { semantic },
        })
    }
}

#[test]
fn qualified_syntax_survives_compilation_and_styles_only_its_language() {
    let json = br##"{
        "name": "Quiet Light example", "document": {"foreground":"#333333"},
        "syntax": {
            "variable:javascript": {"foreground":null,"italic":false},
            "variable": {"foreground":"#7a3e9d","italic":true,"underline":true}
        },
        "semantic": {"variable.readonly":"#aa3731"}
    }"##;
    let source = ThemeSource::from_json(json).unwrap();
    assert_eq!(
        ThemeSource::from_json(source.to_json().unwrap().as_bytes()).unwrap(),
        source
    );
    let bytes = source.compile().unwrap();
    assert_eq!(&bytes[..6], b"LTHM\x02\x00");
    let theme = Theme::from_bytes(&bytes).unwrap();
    assert_eq!(theme.encode().unwrap(), bytes);
    let document_style = Style {
        foreground: Some([0x33, 0x33, 0x33, 255]),
        ..Style::default()
    };

    for (metadata, foreground, italic) in [
        (&JS, document_style.foreground, false),
        (&TS, Some([0x7a, 0x3e, 0x9d, 255]), true),
    ] {
        let variable = Style {
            foreground,
            italic: Some(italic),
            underline: Some(true),
            ..Style::default()
        };
        for mode in [Mode::Combined, Mode::SemanticOnly] {
            let doc = tokenize(&mut Variables(metadata), "label label label", mode).unwrap();
            let spans = theme.prepare(doc.metadata()).compose(&doc).unwrap();
            let style_at = |byte| {
                spans
                    .iter()
                    .find(|s| s.range.contains(&byte))
                    .unwrap()
                    .style
            };
            assert_eq!(
                style_at(0),
                if mode == Mode::Combined {
                    variable
                } else {
                    document_style
                }
            );
            assert_eq!(style_at(6), variable);
            assert_eq!(
                style_at(12),
                Style {
                    foreground: Some([0xaa, 0x37, 0x31, 255]),
                    ..variable
                }
            );
        }
    }
    let mut v1 = bytes;
    v1[4] = 1;
    assert!(Theme::from_bytes(&v1).is_err());
}

#[test]
fn invalid_syntax_selectors_are_rejected_at_the_source() {
    for selector in [
        "variable:",
        ":js",
        "a..b:js",
        "a:js:ts",
        "*:js",
        "a:*",
        "a:js.ts",
    ] {
        let json = serde_json::json!({"name":"Test", "document":{}, "syntax":{(selector):{}}});
        let error = ThemeSource::from_json(json.to_string().as_bytes()).unwrap_err();
        assert!(error.to_string().contains(selector), "{error}");
    }
}
