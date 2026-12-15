use std::convert::Infallible;

use lumink_core::{
    ColorPatch, Language, LanguageMetadata, Legend, Mode, SemanticToken, Style, StylePatch,
    SyntaxMode, Theme, TokenStreams, TokenTypeId, VscodeSelector, VscodeSyntaxBuilder,
    tokenize_with_syntax,
};

static METADATA: LanguageMetadata = LanguageMetadata::new(
    "test",
    &[],
    Legend {
        token_types: &[
            "comment",
            "string",
            "keyword",
            "number",
            "regexp",
            "operator",
            "struct",
            "macro",
            "event",
            "decorator",
            "label",
        ],
        token_modifiers: &[],
    },
    &[Mode::Combined, Mode::SemanticOnly],
);

const SOURCE: &str = "c s k n r o t m e d l";

struct Tokens;

impl Tokens {
    fn semantic() -> Vec<SemanticToken> {
        (0..METADATA.legend.token_types.len() as u32)
            .map(|kind| SemanticToken {
                range: (kind * 2..kind * 2 + 1).into(),
                kind: TokenTypeId(kind),
                modifiers: 0,
            })
            .collect()
    }
}

impl Language for Tokens {
    type Error = Infallible;

    fn metadata(&self) -> &'static LanguageMetadata {
        &METADATA
    }

    fn collect_tokens(&mut self, _: &str, _: Mode) -> Result<TokenStreams, Self::Error> {
        Ok(TokenStreams::SemanticOnly {
            semantic: Self::semantic(),
        })
    }

    fn collect_vscode_tokens(
        &mut self,
        source: &str,
        _mode: Mode,
    ) -> Option<Result<TokenStreams, Self::Error>> {
        let mut builder = VscodeSyntaxBuilder::new();
        builder.push_run((0..source.len() as u32).into(), &["source.test"]);
        let syntax = builder.finish(source).unwrap();
        Some(Ok(TokenStreams::Vscode {
            syntax,
            semantic: Self::semantic(),
        }))
    }
}

fn color(value: u8) -> ColorPatch {
    ColorPatch::Set([value, 0, 0, 255])
}

#[test]
fn standard_defaults_color_non_typescript_tokens_in_both_modes_without_importing_backgrounds() {
    // First scope probes from the independent VS Code c4453f8 registry.
    let mut syntax: Vec<_> = [
        "comment",
        "string",
        "keyword.control",
        "constant.numeric",
        "constant.regexp",
        "keyword.operator",
        "entity.name.type.struct",
        "entity.name.function.preprocessor",
        "variable.other.event",
        "entity.name.decorator",
    ]
    .into_iter()
    .enumerate()
    .map(|(index, scope)| {
        (
            VscodeSelector::parse(scope).unwrap(),
            StylePatch {
                foreground: color(index as u8 + 10),
                background: color(99),
                italic: Some(true),
                ..StylePatch::default()
            },
        )
    })
    .collect();
    syntax.push((
        VscodeSelector::parse("source.test").unwrap(),
        StylePatch {
            foreground: color(2),
            background: color(3),
            bold: Some(true),
            ..StylePatch::default()
        },
    ));
    let theme = Theme {
        document_style: StylePatch {
            foreground: color(1),
            background: color(4),
            ..StylePatch::default()
        },
        vscode_syntax: Some(syntax),
        ..Theme::default()
    };
    let prepared = theme.prepare(&METADATA);
    for mode in [Mode::Combined, Mode::SemanticOnly] {
        let document = tokenize_with_syntax(&mut Tokens, SOURCE, mode, SyntaxMode::Vscode).unwrap();
        let styled = prepared.compose_document(&document).unwrap();
        let mut actual = vec![Style::default(); SOURCE.len()];
        for span in styled.spans() {
            actual[span.range.clone()].fill(span.style);
        }
        let base = Style {
            foreground: Some([if mode == Mode::Combined { 2 } else { 1 }, 0, 0, 255]),
            background: Some([if mode == Mode::Combined { 3 } else { 4 }, 0, 0, 255]),
            bold: (mode == Mode::Combined).then_some(true),
            ..Style::default()
        };
        let mut expected = vec![base; SOURCE.len()];
        for kind in 0..10 {
            expected[kind * 2] = Style {
                foreground: Some([kind as u8 + 10, 0, 0, 255]),
                italic: Some(true),
                ..base
            };
        }
        assert_eq!(actual, expected, "{mode:?}");
    }
}

#[test]
fn decorator_uses_its_second_probe_when_the_named_decorator_style_is_absent() {
    let theme = Theme {
        vscode_syntax: Some(vec![(
            VscodeSelector::parse("entity.name.function").unwrap(),
            StylePatch {
                foreground: color(5),
                ..StylePatch::default()
            },
        )]),
        ..Theme::default()
    };
    let document =
        tokenize_with_syntax(&mut Tokens, SOURCE, Mode::SemanticOnly, SyntaxMode::Vscode).unwrap();
    let spans = theme.prepare(&METADATA).compose(&document).unwrap();
    assert_eq!(
        spans
            .iter()
            .find(|span| span.range.contains(&18))
            .unwrap()
            .style
            .foreground,
        Some([5, 0, 0, 255])
    );
    assert_eq!(
        spans
            .iter()
            .find(|span| span.range.contains(&20))
            .unwrap()
            .style
            .foreground,
        None
    );
}
