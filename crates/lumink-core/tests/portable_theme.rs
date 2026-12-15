use std::convert::Infallible;

use lumink_core::{
    Capture, CaptureId, ColorPatch, Language, LanguageMetadata, Legend, Mode, Selector,
    SemanticToken, StylePatch, Theme, TokenStreams, TokenTypeId, tokenize,
};

const BASE: [u8; 4] = [1, 2, 3, 4];
const SYNTAX: [u8; 4] = [5, 6, 7, 8];

fn theme() -> Theme<'static> {
    let mut t = Theme::default();
    t.document_style.foreground = ColorPatch::Set(BASE);
    t.styles.insert(
        "string",
        StylePatch {
            foreground: ColorPatch::Set(SYNTAX),
            background: ColorPatch::Set(SYNTAX),
            italic: Some(true),
            ..Default::default()
        },
    );
    let reset = StylePatch {
        foreground: ColorPatch::Document,
        background: ColorPatch::Document,
        italic: Some(false),
        ..Default::default()
    };
    t.semantic_rules.push((
        Selector::parse("parameter.declaration:test").unwrap(),
        reset,
    ));
    t.semantic_rules.push((
        Selector::parse("*.declaration").unwrap(),
        StylePatch {
            italic: Some(true),
            bold: Some(true),
            ..Default::default()
        },
    ));
    t
}

#[test]
fn binary_is_deterministic_and_validates_every_boundary() {
    let t = theme();
    let bytes = t.encode().unwrap();
    let decoded = Theme::from_bytes(&bytes).unwrap();
    assert_eq!(decoded, t);
    assert_eq!(decoded.encode().unwrap(), bytes);
    for len in 0..bytes.len() {
        assert!(Theme::from_bytes(&bytes[..len]).is_err(), "length {len}");
    }
    for (offset, value) in [(0, 255), (4, 3), (14, 3), (15, 255)] {
        let mut invalid = bytes.clone();
        invalid[offset] = value;
        assert!(Theme::from_bytes(&invalid).is_err());
    }
    let mut trailing = bytes;
    trailing.push(0);
    assert!(Theme::from_bytes(&trailing).is_err());
    let mut t = Theme::default();
    t.styles.insert("bad..name", StylePatch::default());
    assert!(t.encode().is_err());
    for bad in ["", "*.", "x:", "a::b", "a.**", "x.m.m", "x.*:test"] {
        assert!(Selector::parse(bad).is_err(), "{bad}");
    }
}

static FIRST: LanguageMetadata = LanguageMetadata {
    language: "test",
    capture_names: &["string.escape", "keyword"],
    legend: Legend {
        token_types: &["parameter", "variable"],
        token_modifiers: &["declaration", "readonly"],
    },
    modes: &[Mode::Combined, Mode::SemanticOnly],
    semantic_fallbacks: &[],
};
static SECOND: LanguageMetadata = LanguageMetadata {
    language: "test",
    capture_names: &["keyword", "string.escape"],
    legend: Legend {
        token_types: &["variable", "parameter"],
        token_modifiers: &["readonly", "declaration"],
    },
    modes: &[Mode::Combined, Mode::SemanticOnly],
    semantic_fallbacks: &[],
};

struct Fixture(&'static LanguageMetadata, u32);
impl Language for Fixture {
    type Error = Infallible;
    fn metadata(&self) -> &'static LanguageMetadata {
        self.0
    }
    fn collect_tokens(&mut self, _: &str, mode: Mode) -> Result<TokenStreams, Self::Error> {
        let semantic = vec![SemanticToken {
            range: (1..2).into(),
            kind: TokenTypeId(self.1),
            modifiers: 1 << self.1,
        }];
        Ok(match mode {
            Mode::SemanticOnly => TokenStreams::SemanticOnly { semantic },
            Mode::SyntaxOnly | Mode::Combined => TokenStreams::Zed {
                captures: vec![Capture {
                    range: (0..2).into(),
                    kind: CaptureId(self.1),
                }],
                semantic,
            },
        })
    }
}

#[test]
fn one_file_binds_to_different_tables_and_resets_to_the_document() {
    let bytes = theme().encode().unwrap();
    let t = Theme::from_bytes(&bytes).unwrap();
    for (meta, index) in [(&FIRST, 0), (&SECOND, 1)] {
        let prepared = t.prepare(meta);
        for mode in [Mode::Combined, Mode::SemanticOnly] {
            let doc = tokenize(&mut Fixture(meta, index), "ab", mode).unwrap();
            let spans = prepared.compose(&doc).unwrap();
            assert_eq!(spans[0].range, 0..1);
            assert_eq!(
                spans[0].style.foreground,
                Some(if mode == Mode::Combined { SYNTAX } else { BASE })
            );
            assert_eq!(spans[1].range, 1..2);
            assert_eq!(spans[1].style.foreground, Some(BASE));
            assert_eq!(spans[1].style.background, None);
            assert_eq!(spans[1].style.italic, Some(false));
            assert_eq!(spans[1].style.bold, Some(true));
        }
    }
    let other = tokenize(&mut Fixture(&SECOND, 1), "ab", Mode::Combined).unwrap();
    assert!(t.prepare(&FIRST).compose(&other).is_err());
}

#[test]
fn a_v1_fixture_keeps_style_tags_and_byte_order_stable() {
    // One named style, no semantic rules, document background reset.
    // The style sets RGBA foreground, disables bold and enables strikethrough.
    let bytes = b"LTHM\x01\x00\x01\x00\x00\x00\x00\x00\x00\x00\x04\x00\x01\x00\x00\x00a\x12\x08\x01\x02\x03\x04";
    let theme = Theme::from_bytes(bytes).unwrap();
    assert_eq!(theme.document_style.background, ColorPatch::Document);
    assert_eq!(
        theme.styles["a"],
        StylePatch {
            foreground: ColorPatch::Set([1, 2, 3, 4]),
            bold: Some(false),
            strikethrough: Some(true),
            ..Default::default()
        }
    );
    assert_eq!(theme.encode().unwrap(), bytes);
}

#[test]
fn a_language_suffix_only_overrides_that_language() {
    static OTHER: LanguageMetadata = LanguageMetadata {
        language: "other",
        capture_names: FIRST.capture_names,
        legend: Legend {
            token_types: FIRST.legend.token_types,
            token_modifiers: FIRST.legend.token_modifiers,
        },
        modes: FIRST.modes,
        semantic_fallbacks: FIRST.semantic_fallbacks,
    };
    let bytes = theme().encode().unwrap();
    let loaded = Theme::from_bytes(&bytes).unwrap();
    for (metadata, expected) in [(&FIRST, BASE), (&OTHER, SYNTAX)] {
        let doc = tokenize(&mut Fixture(metadata, 0), "ab", Mode::Combined).unwrap();
        let spans = loaded.prepare(metadata).compose(&doc).unwrap();
        assert_eq!(spans[1].range, 1..2);
        assert_eq!(spans[1].style.foreground, Some(expected));
        assert_eq!(spans[1].style.bold, Some(true));
    }
}
