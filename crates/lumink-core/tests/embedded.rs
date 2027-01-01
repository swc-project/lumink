use std::{cell::Cell, convert::Infallible};

use lumink_core::{
    ByteRange, Capture, CaptureId, EmbeddedError, EmbeddedHighlighter, EmbeddedLayer,
    EmbeddedRegion, Highlighter, InvalidOutput, Language, LanguageMetadata, LanguageOutput, Legend,
    Mode, Selector, SemanticToken, Style, StylePatch, SyntaxMode, Theme, TokenStreams, TokenTypeId,
    TokenizedDocument, VscodeSelector, VscodeSyntaxBuilder,
};

static METADATA: LanguageMetadata = LanguageMetadata::new(
    "host",
    &[],
    Legend {
        token_types: &[],
        token_modifiers: &[],
    },
    &[Mode::Combined],
);

struct Host<'a> {
    ordinary: &'a Cell<usize>,
    embedded: &'a Cell<usize>,
    regions: Vec<EmbeddedRegion<'static>>,
}

impl Language for Host<'_> {
    type Error = Infallible;

    fn metadata(&self) -> &'static LanguageMetadata {
        &METADATA
    }

    fn collect_tokens(&mut self, _: &str, _: Mode) -> Result<TokenStreams, Self::Error> {
        self.ordinary.set(self.ordinary.get() + 1);
        Ok(TokenStreams::Zed {
            captures: vec![],
            semantic: vec![],
        })
    }

    fn collect_embedded_tokens<'source>(
        &mut self,
        _: &'source str,
        _: Mode,
        _: SyntaxMode,
    ) -> Option<Result<LanguageOutput<'source>, Self::Error>> {
        self.embedded.set(self.embedded.get() + 1);
        Some(Ok(LanguageOutput {
            tokens: TokenStreams::Zed {
                captures: vec![],
                semantic: vec![],
            },
            embedded: self.regions.clone(),
        }))
    }
}

#[test]
fn ordinary_highlighting_never_discovers_embedded_regions() {
    let ordinary = Cell::new(0);
    let embedded = Cell::new(0);
    let host = Host {
        ordinary: &ordinary,
        embedded: &embedded,
        regions: vec![],
    };
    let mut highlighter = Highlighter::with_mode(host, &Theme::default(), Mode::Combined).unwrap();
    highlighter.highlight_document("abc").unwrap();
    assert_eq!((ordinary.get(), embedded.get()), (1, 0));
}

#[test]
fn borrowed_hosts_use_the_specialized_hook_once_and_unknown_ids_keep_parent_output() {
    let ordinary = Cell::new(0);
    let embedded = Cell::new(0);
    let mut host = Host {
        ordinary: &ordinary,
        embedded: &embedded,
        regions: vec![EmbeddedRegion {
            language_id: "unregistered",
            range: (1..2).into(),
        }],
    };
    let root = Highlighter::with_mode(&mut host, &Theme::default(), Mode::Combined).unwrap();
    let mut highlighter = EmbeddedHighlighter::new(root);
    let document = highlighter.highlight_document("abc").unwrap();
    let next = highlighter.highlight_document("xyz").unwrap();
    drop(highlighter);
    assert_eq!((ordinary.get(), embedded.get()), (0, 2));
    assert_eq!(document.layers().len(), 1);
    assert_eq!(document.layers()[0].tokens().source(), "abc");
    assert_eq!(next.layers()[0].tokens().source(), "xyz");
    assert_eq!(document.styled().spans()[0].range, 0..3);
}

// Fixture documents start with a label and embed `language:body` in backticks.
struct TaggedText(&'static LanguageMetadata);

const fn tagged_metadata(language: &'static str) -> LanguageMetadata {
    LanguageMetadata::new(
        language,
        &["label"],
        Legend {
            token_types: &["variable"],
            token_modifiers: &["declaration"],
        },
        &[Mode::Combined],
    )
}

static MARKUP: LanguageMetadata = tagged_metadata("markup");

impl TaggedText {
    fn tokens(source: &str, syntax: SyntaxMode) -> TokenStreams {
        let end = source.split_whitespace().next().unwrap().len() as u32;
        let semantic = vec![SemanticToken {
            range: (0..end).into(),
            kind: TokenTypeId(0),
            modifiers: 1,
        }];
        match syntax {
            SyntaxMode::Zed => TokenStreams::Zed {
                captures: vec![Capture {
                    range: (0..end).into(),
                    kind: CaptureId(0),
                }],
                semantic,
            },
            SyntaxMode::Vscode => {
                let mut scopes = VscodeSyntaxBuilder::new();
                scopes.push_run((0..end).into(), &["source.markup", "entity.name.label"]);
                TokenStreams::Vscode {
                    syntax: scopes.finish(source).unwrap(),
                    semantic,
                }
            }
        }
    }
}

impl Language for TaggedText {
    type Error = Infallible;

    fn metadata(&self) -> &'static LanguageMetadata {
        self.0
    }

    fn collect_tokens(&mut self, source: &str, _: Mode) -> Result<TokenStreams, Self::Error> {
        Ok(Self::tokens(source, SyntaxMode::Zed))
    }

    fn collect_vscode_tokens(
        &mut self,
        source: &str,
        _mode: Mode,
    ) -> Option<Result<TokenStreams, Self::Error>> {
        Some(Ok(Self::tokens(source, SyntaxMode::Vscode)))
    }

    fn collect_embedded_tokens<'source>(
        &mut self,
        source: &'source str,
        _: Mode,
        syntax: SyntaxMode,
    ) -> Option<Result<LanguageOutput<'source>, Self::Error>> {
        let mut embedded = Vec::new();
        let mut ticks = source.match_indices('`');
        while let (Some((open, _)), Some((close, _))) = (ticks.next(), ticks.next()) {
            let (language_id, body) = source[open + 1..close].split_once(':').unwrap();
            embedded.push(EmbeddedRegion {
                language_id,
                range: ((close - body.len()) as u32..close as u32).into(),
            });
        }
        Some(Ok(LanguageOutput {
            tokens: Self::tokens(source, syntax),
            embedded,
        }))
    }
}

fn label_theme(syntax: SyntaxMode) -> Theme<'static> {
    let label = StylePatch {
        bold: Some(true),
        ..StylePatch::default()
    };
    let mut theme = match syntax {
        SyntaxMode::Zed => Theme {
            styles: [("label", label)].into(),
            ..Theme::default()
        },
        SyntaxMode::Vscode => Theme {
            vscode_syntax: Some(vec![(
                VscodeSelector::parse("source.markup entity.name.label").unwrap(),
                label,
            )]),
            ..Theme::default()
        },
    };
    theme.semantic_rules.push((
        Selector::parse("variable.declaration").unwrap(),
        StylePatch {
            italic: Some(true),
            ..StylePatch::default()
        },
    ));
    theme
}

fn assert_host_tokens_match(
    root: &EmbeddedLayer<'_>,
    ordinary: &TokenizedDocument<'_>,
    syntax: SyntaxMode,
) {
    let host = root.tokens();
    assert_eq!(root.range(), (0..ordinary.source().len() as u32).into());
    assert_eq!(host.source(), ordinary.source());
    assert_eq!(host.metadata().language, ordinary.metadata().language);
    assert_eq!(host.syntax_mode(), Some(syntax));
    assert_eq!(host.semantic_tokens(), ordinary.semantic_tokens());
    assert_eq!(host.captures(), ordinary.captures());
    if syntax == SyntaxMode::Vscode {
        let actual = host.vscode_syntax().unwrap().runs();
        let expected = ordinary.vscode_syntax().unwrap().runs();
        assert_eq!(actual.collect::<Vec<_>>(), expected.collect::<Vec<_>>());
    }
}

#[test]
fn host_tokens_and_styles_match_ordinary_highlighting_without_children() {
    let source = "名 plain text";
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        let mut host =
            Highlighter::with_mode(TaggedText(&MARKUP), &label_theme(syntax), Mode::Combined)
                .unwrap();
        let ordinary = host.highlight_document(source).unwrap();
        let embedded = EmbeddedHighlighter::new(host)
            .highlight_document(source)
            .unwrap();
        let [root] = embedded.layers() else {
            panic!("expected only the host layer")
        };
        assert_host_tokens_match(root, ordinary.tokens(), syntax);
        let spans = ordinary.styled().spans();
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].range, 0.."名".len());
        assert_eq!(spans[0].style.bold, Some(true));
        assert_eq!(spans[0].style.italic, Some(true));
        assert_eq!(embedded.styled().spans(), spans);
    }
}

#[test]
fn child_highlighting_preserves_root_tokens_and_overrides_body_styles() {
    static CHILD: LanguageMetadata = tagged_metadata("child");
    // A single host label spans both delimiters and the child body.
    let source = "名`child:猫`末";
    let child_style = Style {
        underline: Some(true),
        ..Style::default()
    };
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        let mut host =
            Highlighter::with_mode(TaggedText(&MARKUP), &label_theme(syntax), Mode::Combined)
                .unwrap();
        let ordinary = host.highlight_document(source).unwrap();
        let mut highlighter = EmbeddedHighlighter::new(host);
        let child_theme = Theme {
            vscode_syntax: (syntax == SyntaxMode::Vscode).then(Vec::new),
            semantic_rules: vec![(
                Selector::parse("variable.declaration").unwrap(),
                child_style.into(),
            )],
            ..Theme::default()
        };
        highlighter
            .register(
                Highlighter::with_mode(TaggedText(&CHILD), &child_theme, Mode::Combined).unwrap(),
            )
            .unwrap();
        let embedded = highlighter.highlight_document(source).unwrap();
        let [root, child] = embedded.layers() else {
            panic!("expected the host and its child")
        };
        assert_host_tokens_match(root, ordinary.tokens(), syntax);
        assert_eq!(child.tokens().source(), "猫");

        let [host_span] = ordinary.styled().spans() else {
            panic!("expected one host style covering the source")
        };
        assert_eq!(host_span.range, 0..source.len());
        assert_eq!(host_span.style.bold, Some(true));
        assert_eq!(host_span.style.italic, Some(true));
        let spans: Vec<_> = embedded
            .styled()
            .spans()
            .iter()
            .map(|span| (&source[span.range.clone()], span.style))
            .collect();
        assert_eq!(
            spans,
            [
                ("名`child:", host_span.style),
                ("猫", child_style),
                ("`末", host_span.style)
            ]
        );
    }
}

#[test]
fn aliases_share_a_child_and_registration_is_atomic() {
    static CHILD: LanguageMetadata = tagged_metadata("child");
    static OTHER: LanguageMetadata = tagged_metadata("other");
    let theme = label_theme(SyntaxMode::Vscode);
    let bind =
        |metadata| Highlighter::with_mode(TaggedText(metadata), &theme, Mode::Combined).unwrap();
    let mut highlighter = EmbeddedHighlighter::new(bind(&MARKUP));
    assert!(matches!(
        highlighter.register_with_aliases(bind(&CHILD), &["kid", "markup"]),
        Err(EmbeddedError::DuplicateLanguage("markup"))
    ));
    highlighter
        .register_with_aliases(bind(&CHILD), &["kid"])
        .unwrap();
    assert!(matches!(
        highlighter.register_with_aliases(bind(&OTHER), &["kid"]),
        Err(EmbeddedError::DuplicateLanguage("kid"))
    ));
    let document = highlighter
        .highlight_document("title `kid:一` `child:二` `other:三`")
        .unwrap();
    let layers: Vec<_> = document.layers()[1..]
        .iter()
        .map(|layer| (layer.tokens().metadata().language, layer.tokens().source()))
        .collect();
    assert_eq!(layers, [("child", "一"), ("child", "二")]);
}

#[test]
fn child_language_ids_and_byte_ranges_are_independent_of_host_syntax() {
    static ALPHA: LanguageMetadata = tagged_metadata("alpha");
    static BETA: LanguageMetadata = tagged_metadata("beta");
    let source = "名 🙂\r\n`beta:猫` / `alpha:β`!";
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        let theme = label_theme(syntax);
        let bind = |metadata| {
            Highlighter::with_mode(TaggedText(metadata), &theme, Mode::Combined).unwrap()
        };
        let mut highlighter = EmbeddedHighlighter::new(bind(&MARKUP));
        highlighter.register(bind(&ALPHA)).unwrap();
        highlighter.register(bind(&BETA)).unwrap();
        let document = highlighter.highlight_document(source).unwrap();
        let (root, children) = document.layers().split_first().unwrap();
        assert_eq!(root.tokens().syntax_mode(), Some(syntax));
        let regions: Vec<_> = children
            .iter()
            .map(|child| {
                (
                    child.tokens().metadata().language,
                    child.range(),
                    child.tokens().source(),
                )
            })
            .collect();
        assert_eq!(
            regions,
            [
                ("beta", ByteRange::from(16..19), "猫"),
                ("alpha", ByteRange::from(30..32), "β")
            ]
        );
    }
}

#[cfg(debug_assertions)]
#[test]
fn malformed_regions_are_rejected_before_scheduling() {
    for (source, regions, expected) in [
        ("abc", &[(2, 1)][..], InvalidOutput::EmbeddedRange(0)),
        ("abc", &[(0, 4)][..], InvalidOutput::EmbeddedRange(0)),
        ("名x", &[(1, 3)][..], InvalidOutput::EmbeddedRange(0)),
        ("abc", &[(0, 3)][..], InvalidOutput::EmbeddedRange(0)),
        (
            "abcd",
            &[(0, 2), (1, 3)][..],
            InvalidOutput::EmbeddedOverlap(1),
        ),
    ] {
        let ordinary = Cell::new(0);
        let embedded = Cell::new(0);
        let host = Host {
            ordinary: &ordinary,
            embedded: &embedded,
            regions: regions
                .iter()
                .map(|&(start, end)| EmbeddedRegion {
                    language_id: "host",
                    range: ByteRange { start, end },
                })
                .collect(),
        };
        let root = Highlighter::with_mode(host, &Theme::default(), Mode::Combined).unwrap();
        let mut highlighter = EmbeddedHighlighter::new(root);
        assert!(matches!(
            highlighter.highlight_document(source),
            Err(EmbeddedError::Invalid { error, .. }) if error == expected
        ));
        assert_eq!(embedded.get(), 1);
    }
}

#[cfg(not(debug_assertions))]
#[test]
fn embedding_still_requires_progress() {
    let calls = Cell::new(0);
    let host = Host {
        ordinary: &Cell::new(0),
        embedded: &calls,
        regions: vec![EmbeddedRegion {
            language_id: "child",
            range: (0..3).into(),
        }],
    };
    let theme = Theme::default();
    let root = Highlighter::with_mode(host, &theme, Mode::Combined).unwrap();
    let mut highlighter = EmbeddedHighlighter::new(root);
    highlighter
        .register(Highlighter::with_mode(FailingChild, &theme, Mode::Combined).unwrap())
        .unwrap();
    let document = highlighter.highlight_document("abc").unwrap();
    assert_eq!(document.layers().len(), 1);
    assert_eq!(calls.get(), 1);
}

#[test]
fn duplicate_ids_do_not_replace_the_registered_highlighter() {
    let ordinary = Cell::new(0);
    let embedded = Cell::new(0);
    let host = || Host {
        ordinary: &ordinary,
        embedded: &embedded,
        regions: vec![],
    };
    let theme = Theme::default();
    let mut highlighter =
        EmbeddedHighlighter::new(Highlighter::with_mode(host(), &theme, Mode::Combined).unwrap());
    assert!(matches!(
        highlighter.register(Highlighter::with_mode(host(), &theme, Mode::Combined).unwrap()),
        Err(EmbeddedError::DuplicateLanguage("host"))
    ));
    highlighter.highlight_document("abc").unwrap();
    assert_eq!(embedded.get(), 1);
}

struct Nested<'a>(&'a Cell<usize>);

impl Language for Nested<'_> {
    type Error = Infallible;
    fn metadata(&self) -> &'static LanguageMetadata {
        &METADATA
    }
    fn collect_tokens(&mut self, _: &str, _: Mode) -> Result<TokenStreams, Self::Error> {
        panic!("the embedded hook supplies tokens from the same collection")
    }
    fn collect_embedded_tokens<'source>(
        &mut self,
        source: &'source str,
        _: Mode,
        _: SyntaxMode,
    ) -> Option<Result<LanguageOutput<'source>, Self::Error>> {
        self.0.set(self.0.get() + 1);
        Some(Ok(LanguageOutput {
            tokens: TokenStreams::Zed {
                captures: vec![],
                semantic: vec![],
            },
            embedded: if source.starts_with('(') {
                vec![EmbeddedRegion {
                    language_id: "host",
                    range: (1..source.len() as u32 - 1).into(),
                }]
            } else {
                vec![]
            },
        }))
    }
}

#[test]
fn nested_regions_accumulate_offsets_without_recursive_collection() {
    let count = Cell::new(0);
    let root = Highlighter::with_mode(Nested(&count), &Theme::default(), Mode::Combined).unwrap();
    let mut highlighter = EmbeddedHighlighter::new(root);
    let source = format!("{}名{}", "(".repeat(256), ")".repeat(256));
    let document = highlighter.highlight_document(&source).unwrap();
    assert_eq!(count.get(), 257);
    assert_eq!(document.layers().last().unwrap().range(), (256..259).into());
    assert_eq!(document.layers().last().unwrap().tokens().source(), "名");
    assert_eq!(document.styled().spans()[0].range, 0..source.len());
}

struct FailingChild;

impl Language for FailingChild {
    type Error = std::io::Error;

    fn metadata(&self) -> &'static LanguageMetadata {
        static CHILD: LanguageMetadata = LanguageMetadata::new(
            "child",
            &[],
            Legend {
                token_types: &[],
                token_modifiers: &[],
            },
            &[Mode::Combined],
        );
        &CHILD
    }

    fn collect_tokens(&mut self, _: &str, _: Mode) -> Result<TokenStreams, Self::Error> {
        Err(std::io::Error::other("child failure"))
    }
}

#[test]
fn child_failure_retains_language_root_range_and_original_error() {
    let ordinary = Cell::new(0);
    let embedded = Cell::new(0);
    let host = Host {
        ordinary: &ordinary,
        embedded: &embedded,
        regions: vec![EmbeddedRegion {
            language_id: "child",
            range: (1..4).into(),
        }],
    };
    let theme = Theme::default();
    let mut highlighter =
        EmbeddedHighlighter::new(Highlighter::with_mode(host, &theme, Mode::Combined).unwrap());
    highlighter
        .register(Highlighter::with_mode(FailingChild, &theme, Mode::Combined).unwrap())
        .unwrap();
    match highlighter.highlight_document("(名)").unwrap_err() {
        EmbeddedError::Language {
            language,
            range,
            error,
        } => {
            assert_eq!(language, "child");
            assert_eq!(range, (1..4).into());
            assert_eq!(
                error.downcast_ref::<std::io::Error>().unwrap().to_string(),
                "child failure"
            );
        }
        error => panic!("unexpected error: {error}"),
    }
}

struct WrongMode;

impl Language for WrongMode {
    type Error = Infallible;
    fn metadata(&self) -> &'static LanguageMetadata {
        &METADATA
    }
    fn collect_tokens(&mut self, _: &str, _: Mode) -> Result<TokenStreams, Self::Error> {
        panic!("the embedded hook supplies tokens")
    }
    fn collect_embedded_tokens<'source>(
        &mut self,
        _: &'source str,
        _: Mode,
        _: SyntaxMode,
    ) -> Option<Result<LanguageOutput<'source>, Self::Error>> {
        Some(Ok(LanguageOutput {
            tokens: TokenStreams::SemanticOnly { semantic: vec![] },
            embedded: vec![],
        }))
    }
}

#[test]
fn specialized_host_output_keeps_the_ordinary_stream_validation() {
    let root = Highlighter::with_mode(WrongMode, &Theme::default(), Mode::Combined).unwrap();
    let mut highlighter = EmbeddedHighlighter::new(root);
    let result = highlighter.highlight_document("abc");
    if !cfg!(debug_assertions) {
        assert!(result.is_ok());
        return;
    }
    assert!(matches!(
        result,
        Err(EmbeddedError::Invalid {
            error: InvalidOutput::WrongOutputMode {
                requested: Mode::Combined,
                returned: Mode::SemanticOnly
            },
            ..
        })
    ));
}
