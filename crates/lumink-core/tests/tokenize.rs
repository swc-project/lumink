mod support;

use lumink_core::{
    InvalidOutput, Language, LanguageMetadata, Legend, Mode, PositionEncoding, SemanticToken,
    SyntaxMode, TokenStreams, TokenizeError, encode_semantic_tokens, tokenize, tokenize_semantic,
    tokenize_with_syntax,
};
use support::{Fixture, capture, token};

#[test]
fn orders_semantic_tokens_and_preserves_capture_ties() {
    let mut language = Fixture(Some(TokenStreams::Zed {
        captures: vec![
            capture(0, 4, 0),
            capture(0, 3, 1),
            capture(0, 3, 2),
            capture(3, 4, 0),
        ],
        semantic: vec![token(3, 4, 0, 0), token(0, 3, 0, 1)],
    }));
    let document = tokenize(&mut language, "名x", Mode::Combined).unwrap();
    assert!(language.0.is_none());
    assert_eq!(document.source(), "名x");
    assert_eq!(
        document.captures().unwrap(),
        [
            capture(0, 4, 0),
            capture(0, 3, 1),
            capture(0, 3, 2),
            capture(3, 4, 0),
        ]
    );
    assert_eq!(
        document.semantic_tokens(),
        [token(0, 3, 0, 1), token(3, 4, 0, 0)]
    );
}

fn check_adapter_output(
    result: Result<lumink_core::TokenizedDocument<'_>, TokenizeError<std::convert::Infallible>>,
    expected: InvalidOutput,
) {
    if cfg!(debug_assertions) {
        assert!(
            matches!(result, Err(TokenizeError::Invalid(error)) if error == expected),
            "expected {expected:?}, got {result:?}"
        );
    } else {
        // Never style the malformed streams.
        result.unwrap();
    }
}

#[test]
fn stream_checks_follow_debug_assertions() {
    let cases = [
        (
            vec![capture(1, 3, 0)],
            vec![],
            InvalidOutput::CaptureRange(0),
        ),
        (vec![capture(0, 3, 3)], vec![], InvalidOutput::CaptureId(0)),
        (
            vec![capture(3, 4, 0), capture(0, 3, 1)],
            vec![],
            InvalidOutput::CaptureOrder(1),
        ),
        (
            vec![capture(0, 3, 0), capture(0, 4, 1)],
            vec![],
            InvalidOutput::CaptureOrder(1),
        ),
        (
            vec![],
            vec![token(0, 0, 0, 0)],
            InvalidOutput::SemanticRange(0),
        ),
        (
            vec![],
            vec![token(0, 5, 0, 0)],
            InvalidOutput::SemanticRange(0),
        ),
        (
            vec![],
            vec![token(0, 3, 2, 0)],
            InvalidOutput::SemanticType(0),
        ),
        (
            vec![],
            vec![token(0, 3, 0, 2)],
            InvalidOutput::SemanticModifiers(0),
        ),
    ];
    for (captures, semantic, expected) in cases {
        let mut language = Fixture(Some(TokenStreams::Zed { captures, semantic }));
        check_adapter_output(tokenize(&mut language, "名x", Mode::Combined), expected);
    }
}

#[test]
fn preserves_overlapping_semantics_and_equal_start_emission_order() {
    let semantic = vec![
        token(3, 4, 0, 0),
        token(0, 3, 0, 1),
        token(0, 4, 1, 0),
        token(0, 3, 1, 1),
        token(0, 3, 0, 1),
    ];
    for mode in [Mode::Combined, Mode::SemanticOnly] {
        let streams = match mode {
            Mode::SyntaxOnly | Mode::Combined => TokenStreams::Zed {
                captures: vec![],
                semantic: semantic.clone(),
            },
            Mode::SemanticOnly => TokenStreams::SemanticOnly {
                semantic: semantic.clone(),
            },
        };
        let mut language = Fixture(Some(streams));
        let document = tokenize(&mut language, "名x", mode).unwrap();
        assert_eq!(
            document.semantic_tokens(),
            [
                token(0, 3, 0, 1),
                token(0, 4, 1, 0),
                token(0, 3, 1, 1),
                token(0, 3, 0, 1),
                token(3, 4, 0, 0),
            ]
        );
    }
}

#[test]
fn distinguishes_semantic_only_from_an_empty_capture_stream() {
    let mut language = Fixture(Some(TokenStreams::SemanticOnly {
        semantic: vec![token(0, 4, 0, 1)],
    }));
    let document = tokenize(&mut language, "名\n", Mode::SemanticOnly).unwrap();
    assert_eq!(document.mode(), Mode::SemanticOnly);
    assert!(document.captures().is_none());
    assert_eq!(document.semantic_tokens(), [token(0, 4, 0, 1)]);

    let mut language = Fixture(Some(TokenStreams::Zed {
        captures: vec![],
        semantic: vec![],
    }));
    let document = tokenize(&mut language, "", Mode::Combined).unwrap();
    assert_eq!(document.captures(), Some(&[][..]));

    let mut language = Fixture(Some(TokenStreams::SemanticOnly { semantic: vec![] }));
    check_adapter_output(
        tokenize(&mut language, "", Mode::Combined),
        InvalidOutput::WrongOutputMode {
            requested: Mode::Combined,
            returned: Mode::SemanticOnly,
        },
    );
}

#[test]
fn semantic_export_uses_the_same_ordering_and_checks() {
    let mut language = Fixture(Some(TokenStreams::SemanticOnly {
        semantic: vec![token(3, 4, 0, 0), token(0, 3, 1, 1)],
    }));
    let document = tokenize_semantic(&mut language, "名x").unwrap();
    assert!(language.0.is_none());
    assert!(document.captures().is_none());
    assert!(document.syntax_mode().is_none());
    assert_eq!(
        document.semantic_tokens(),
        [token(0, 3, 1, 1), token(3, 4, 0, 0)]
    );

    for (semantic, expected) in [
        (vec![token(1, 3, 0, 0)], InvalidOutput::SemanticRange(0)),
        (vec![token(0, 3, 2, 0)], InvalidOutput::SemanticType(0)),
        (vec![token(0, 3, 0, 2)], InvalidOutput::SemanticModifiers(0)),
    ] {
        let mut language = Fixture(Some(TokenStreams::SemanticOnly { semantic }));
        check_adapter_output(tokenize_semantic(&mut language, "名x"), expected);
    }
}

#[derive(Debug)]
struct SyntaxFailure(SyntaxMode);

static COMBINED_ONLY_METADATA: LanguageMetadata = LanguageMetadata::new(
    "combined-only",
    &["operator"],
    Legend {
        token_types: &["variable", "parameter"],
        token_modifiers: &["declaration"],
    },
    &[Mode::Combined],
);

struct CombinedOnly(Option<Result<TokenStreams, SyntaxFailure>>);

impl Language for CombinedOnly {
    type Error = SyntaxFailure;

    fn metadata(&self) -> &'static LanguageMetadata {
        &COMBINED_ONLY_METADATA
    }

    fn collect_tokens(&mut self, _: &str, mode: Mode) -> Result<TokenStreams, Self::Error> {
        assert_eq!(mode, Mode::Combined);
        self.0.take().expect("expected one collection per request")
    }
}

#[test]
fn default_semantic_collection_exports_lsp_tokens_for_combined_only_languages() {
    let source = "😀 名 = 值";
    let streams = TokenStreams::Zed {
        captures: vec![capture(9, 10, 0)],
        semantic: vec![token(5, 8, 0, 1), token(11, 14, 1, 0)],
    };
    let mut language = CombinedOnly(Some(Ok(streams)));
    let document = tokenize_semantic(&mut language, source).unwrap();
    assert_eq!(document.syntax_mode(), None);
    // 名 is declared at UTF-16 column 3. The parameter 值 starts four columns later.
    assert_eq!(
        encode_semantic_tokens(&document, PositionEncoding::Utf16).unwrap(),
        [0, 3, 1, 0, 1, 0, 4, 1, 1, 0]
    );

    let mut failing = CombinedOnly(Some(Err(SyntaxFailure(SyntaxMode::Zed))));
    assert!(matches!(
        tokenize_semantic(&mut failing, source),
        Err(TokenizeError::Language(SyntaxFailure(SyntaxMode::Zed)))
    ));
}

#[derive(Default)]
struct FailingSyntax {
    syntax_calls: usize,
    semantic_calls: usize,
}

impl Language for FailingSyntax {
    type Error = SyntaxFailure;

    fn metadata(&self) -> &'static LanguageMetadata {
        &COMBINED_ONLY_METADATA
    }

    fn collect_tokens(&mut self, _: &str, mode: Mode) -> Result<TokenStreams, Self::Error> {
        assert_eq!(mode, Mode::Combined);
        self.syntax_calls += 1;
        Err(SyntaxFailure(SyntaxMode::Zed))
    }

    fn collect_vscode_tokens(
        &mut self,
        _: &str,
        _mode: Mode,
    ) -> Option<Result<TokenStreams, Self::Error>> {
        self.syntax_calls += 1;
        Some(Err(SyntaxFailure(SyntaxMode::Vscode)))
    }

    fn collect_semantic_tokens(&mut self, source: &str) -> Result<Vec<SemanticToken>, Self::Error> {
        self.semantic_calls += 1;
        Ok(vec![token(0, source.len() as u32, 0, 0)])
    }
}

#[test]
fn independent_semantics_skip_failing_syntax_collectors() {
    let mut language = FailingSyntax::default();
    let source = "name";
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        let result = tokenize_with_syntax(&mut language, source, Mode::Combined, syntax);
        assert!(
            matches!(result, Err(TokenizeError::Language(SyntaxFailure(mode))) if mode == syntax)
        );
    }
    assert_eq!(language.syntax_calls, 2);

    language.syntax_calls = 0;
    let document = tokenize_semantic(&mut language, source).unwrap();
    assert_eq!(document.semantic_tokens(), [token(0, 4, 0, 0)]);
    assert_eq!(language.semantic_calls, 1);
    assert_eq!(language.syntax_calls, 0);
}

#[test]
fn empty_semantics_preserve_the_requested_mode() {
    assert_eq!(Mode::default(), Mode::SyntaxOnly);
    for mode in [Mode::SyntaxOnly, Mode::Combined] {
        let mut language = Fixture(Some(TokenStreams::Zed {
            captures: vec![],
            semantic: vec![],
        }));
        let doc = tokenize(&mut language, "", mode).unwrap();
        assert_eq!(doc.mode(), mode);
        assert_eq!(doc.syntax_mode(), Some(SyntaxMode::Zed));
        assert!(doc.semantic_tokens().is_empty());
    }
}

#[test]
fn syntax_only_overlay_checks_follow_debug_assertions() {
    let mut language = Fixture(Some(TokenStreams::Zed {
        captures: vec![],
        semantic: vec![token(0, 1, 0, 0)],
    }));
    check_adapter_output(
        tokenize(&mut language, "a", Mode::SyntaxOnly),
        InvalidOutput::WrongOutputMode {
            requested: Mode::SyntaxOnly,
            returned: Mode::Combined,
        },
    );
}

#[test]
fn unsupported_modes_are_rejected_before_collection_in_every_build() {
    let mut language = CombinedOnly(None);
    assert!(matches!(
        tokenize(&mut language, "name", Mode::SemanticOnly),
        Err(TokenizeError::Invalid(InvalidOutput::UnsupportedMode(
            Mode::SemanticOnly
        )))
    ));
}
