#![cfg(feature = "source")]

use std::convert::Infallible;

use lumink_core::{
    Language, LanguageMetadata, Legend, Mode, SemanticFallback, SemanticToken, Style, SyntaxMode,
    Theme, TokenStreams, TokenTypeId, VscodeSelector, VscodeSyntaxBuilder, tokenize_with_syntax,
};
use lumink_theme_compiler::ThemeSource;

const THEME: &[u8] = br##"{
    "name":"Example","syntax.mode":"vscode","document":{"foreground":"#aaa"},
    "syntax":{
        "variable.readonly:typescript":"#0ff",
        "source.ts > variable.other":"#b00",
        "variable.other.constant.object.ts, unused":"#070",
        "variable.other.constant.object.ts":{"italic":true,"foreground":"#080","background":"#f00"},
        "variable.other.readwrite.ts":"#00c",
        "variable.other":"#ddd",
        "support.constant":"#456",
        "source.js > variable.other":"#e00"
    },
    "semantic":{"variable.readonly":{"underline":true,"italic":false}}
}"##;

#[test]
fn canonical_and_portable_round_trips_preserve_scope_order() {
    let source = ThemeSource::from_json(THEME).unwrap();
    let canonical = source.to_json().unwrap();
    let restored = ThemeSource::from_json(canonical.as_bytes()).unwrap();
    let keys = source.styles.keys().collect::<Vec<_>>();
    assert_eq!(restored.styles.keys().collect::<Vec<_>>(), keys);
    assert_eq!(keys[0], "variable.readonly:typescript");
    let bytes = restored.compile().unwrap();
    assert_eq!(&bytes[..7], b"LTHM\x03\x00\x01");
    let binary = Theme::from_bytes(&bytes).unwrap();
    assert_eq!(binary.syntax_mode(), SyntaxMode::Vscode);
    let rules = binary.vscode_syntax.as_ref().unwrap();
    assert!(
        rules
            .iter()
            .map(|(s, _)| s.as_str())
            .eq(keys.iter().map(|s| s.as_str()))
    );
    assert_eq!(binary.encode().unwrap(), bytes);
    for length in 0..bytes.len() {
        assert!(Theme::from_bytes(&bytes[..length]).is_err());
    }
    let mut unknown = bytes;
    unknown[6] = 2;
    assert!(Theme::from_bytes(&unknown).is_err());
}

#[test]
fn source_validates_modes_and_native_scope_paths() {
    for invalid in ["null", "1", "\"other\""] {
        let input =
            format!(r#"{{"name":"n","document":{{}},"syntax":{{}},"syntax.mode":{invalid}}}"#);
        assert!(ThemeSource::from_json(input.as_bytes()).is_err());
    }
    for input in ["", "a..b", "a > > b", "> a", "a >", "a,,b"] {
        assert!(VscodeSelector::parse(input).is_err(), "{input:?}");
    }
    for input in [
        r#"{"name":"n","document":{},"syntax":{}}"#,
        r#"{"name":"n","syntax.mode":"zed","document":{},"syntax":{}}"#,
    ] {
        let source = ThemeSource::from_json(input.as_bytes()).unwrap();
        assert_eq!(source.syntax_mode, SyntaxMode::Zed);
        assert!(!source.to_json().unwrap().contains("syntax.mode"));
        let bytes = source.compile().unwrap();
        assert_eq!(
            Theme::from_bytes(&bytes).unwrap().syntax_mode(),
            SyntaxMode::Zed
        );
    }
    let empty =
        ThemeSource::from_json(br#"{"name":"n","syntax.mode":"vscode","document":{},"syntax":{}}"#)
            .unwrap()
            .compile()
            .unwrap();
    assert_eq!(
        Theme::from_bytes(&empty).unwrap().syntax_mode(),
        SyntaxMode::Vscode
    );
}

struct Variables;
static TYPESCRIPT: LanguageMetadata = LanguageMetadata::new(
    "typescript",
    &["variable"],
    Legend {
        token_types: &["variable", "unknown"],
        token_modifiers: &["readonly", "defaultLibrary"],
    },
    &[Mode::Combined, Mode::SemanticOnly],
)
.with_semantic_fallbacks(&[
    SemanticFallback::vscode("variable", &[], &["variable.other.readwrite.ts"]),
    SemanticFallback::vscode(
        "variable",
        &["readonly"],
        &["variable.other.constant.object.ts"],
    ),
]);
impl Language for Variables {
    type Error = Infallible;
    fn metadata(&self) -> &'static LanguageMetadata {
        &TYPESCRIPT
    }
    fn collect_tokens(&mut self, _: &str, mode: Mode) -> Result<TokenStreams, Self::Error> {
        let semantic = [(0, 0), (0, 1), (0, 3), (1, 0)]
            .into_iter()
            .enumerate()
            .map(|(i, (kind, modifiers))| SemanticToken {
                range: (i as u32..i as u32 + 1).into(),
                kind: TokenTypeId(kind),
                modifiers,
            })
            .collect();
        Ok(match mode {
            Mode::SemanticOnly => TokenStreams::SemanticOnly { semantic },
            Mode::SyntaxOnly | Mode::Combined => TokenStreams::Zed {
                semantic,
                captures: Vec::new(),
            },
        })
    }

    fn collect_vscode_tokens(
        &mut self,
        source: &str,
        _mode: Mode,
    ) -> Option<Result<TokenStreams, Self::Error>> {
        let TokenStreams::SemanticOnly { semantic } =
            self.collect_tokens(source, Mode::SemanticOnly).unwrap()
        else {
            unreachable!()
        };
        let mut builder = VscodeSyntaxBuilder::new();
        builder.push_run(
            (0..4).into(),
            &["source.ts", "meta.group.ts", "variable.other.readwrite.ts"],
        );
        let syntax = builder.finish(source).unwrap();
        Some(Ok(TokenStreams::Vscode { syntax, semantic }))
    }
}

#[test]
fn semantic_probes_use_typescript_scopes_and_explicit_fields() {
    let bytes = ThemeSource::from_json(THEME).unwrap().compile().unwrap();
    let theme = Theme::from_bytes(&bytes).unwrap();
    let doc = tokenize_with_syntax(
        &mut Variables,
        "abcd",
        Mode::SemanticOnly,
        theme.syntax_mode(),
    )
    .unwrap();
    let prepared = theme.prepare(doc.metadata());
    assert_eq!(prepared.syntax_mode(), SyntaxMode::Vscode);
    let spans = prepared.compose(&doc).unwrap();
    let style = |byte| {
        spans
            .iter()
            .find(|span| span.range.contains(&byte))
            .unwrap()
            .style
    };
    let readonly = Style {
        foreground: Some([0, 0x88, 0, 255]),
        italic: Some(false),
        underline: Some(true),
        ..Style::default()
    };
    assert_eq!(style(0).foreground, Some([0, 0, 0xcc, 255]));
    assert_eq!(style(1), readonly);
    assert_eq!(
        style(2),
        Style {
            foreground: Some([0x44, 0x55, 0x66, 255]),
            ..readonly
        }
    );
    assert_eq!(
        style(3),
        Style {
            foreground: Some([0xaa, 0xaa, 0xaa, 255]),
            ..Style::default()
        }
    );
    let zed =
        tokenize_with_syntax(&mut Variables, "abcd", Mode::Combined, SyntaxMode::Zed).unwrap();
    assert!(prepared.compose(&zed).is_err());
}

#[test]
fn compiled_styles_combine_scope_context_fallbacks_and_explicit_resets_in_both_modes() {
    let bytes = ThemeSource::from_json(
        br##"{
            "name": "Style composition",
            "syntax.mode": "vscode",
            "document": {
                "foreground": "#101010", "background": "#202020",
                "bold": false, "italic": false, "underline": false, "strikethrough": false
            },
            "syntax": {
                "source.ts": { "bold": true },
                "variable.other.readwrite.ts": "#505050",
                "meta.group.ts variable.other.readwrite.ts": {
                    "foreground": "#606060", "background": "#707070", "strikethrough": true
                },
                "variable.other.constant.object.ts": { "foreground": "#909090", "italic": true }
            },
            "semantic": {
                "variable": { "bold": false },
                "variable.readonly": { "underline": true },
                "variable.readonly.defaultLibrary": {
                    "foreground": null, "background": null,
                    "italic": false, "underline": false, "strikethrough": true
                }
            }
        }"##,
    )
    .unwrap()
    .compile()
    .unwrap();
    let theme = Theme::from_bytes(&bytes).unwrap();
    let document_style = Style {
        foreground: Some([0x10, 0x10, 0x10, 255]),
        background: Some([0x20, 0x20, 0x20, 255]),
        bold: Some(false),
        italic: Some(false),
        underline: Some(false),
        strikethrough: Some(false),
    };
    for mode in [Mode::Combined, Mode::SemanticOnly] {
        let document =
            tokenize_with_syntax(&mut Variables, "abcd\r\n", mode, SyntaxMode::Vscode).unwrap();
        let spans = theme
            .prepare(document.metadata())
            .compose(&document)
            .unwrap();
        let lower = if mode == Mode::Combined {
            Style {
                foreground: Some([0x60, 0x60, 0x60, 255]),
                background: Some([0x70, 0x70, 0x70, 255]),
                bold: Some(true),
                strikethrough: Some(true),
                ..document_style
            }
        } else {
            document_style
        };
        let mut actual = [Style::default(); 6];
        for span in spans {
            actual[span.range].fill(span.style);
        }
        assert_eq!(
            actual,
            [
                Style {
                    foreground: Some([0x50, 0x50, 0x50, 255]),
                    bold: Some(false),
                    ..lower
                },
                Style {
                    foreground: Some([0x90, 0x90, 0x90, 255]),
                    bold: Some(false),
                    italic: Some(true),
                    underline: Some(true),
                    ..lower
                },
                Style {
                    strikethrough: Some(true),
                    ..document_style
                },
                lower,
                document_style,
                document_style,
            ],
            "{mode:?}"
        );
    }
}

#[test]
fn v3_rejects_repeated_selector_keys() {
    let mut bytes = ThemeSource::from_json(
        br#"{"name":"n","syntax.mode":"vscode","document":{},"syntax":{"a":{},"b":{}}}"#,
    )
    .unwrap()
    .compile()
    .unwrap();
    let second = bytes.iter().rposition(|&b| b == b'b').unwrap();
    bytes[second] = b'a';
    assert!(Theme::from_bytes(&bytes).is_err());
}
