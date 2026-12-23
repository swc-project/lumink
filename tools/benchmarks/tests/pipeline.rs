//! Exercise checked-in benchmark sets by default and downloaded sets on request.

#[path = "../benches/support/mod.rs"]
mod support;

use lumink_core::{
    Language, Mode, SyntaxMode, TokenStreams, render_html, tokenize, tokenize_with_syntax,
};
use std::{collections::BTreeSet, fmt::Debug};
use support::{Pipeline, corpus::samples};

fn check_profile<L: Language + Default>(name: &str, semantic: bool) {
    let metadata = L::default().metadata();
    assert!(metadata.modes.contains(&Mode::SyntaxOnly));
    // Markdown and YAML accept SemanticOnly but never emit semantic tokens.
    let has_semantics =
        metadata.modes.contains(&Mode::SemanticOnly) && !metadata.legend.token_types.is_empty();
    assert_eq!(semantic, has_semantics, "{name}");
    if semantic {
        assert!(metadata.modes.contains(&Mode::Combined));
    }
}

#[test]
fn catalog_matches_the_adapters_and_covers_three_sizes_each() {
    let mut languages = BTreeSet::new();
    macro_rules! register {
        ($($(#[$attr:meta])* $id:ident: $adapter:ty, $profile:ident;)*) => {
            $(
                assert!(languages.insert(stringify!($id)));
                $(#[$attr])*
                check_profile::<$adapter>(stringify!($id), stringify!($profile) == "semantic");
            )*
        };
    }
    support::languages!(register);
    let mut keys = BTreeSet::new();
    for sample in samples() {
        assert!(languages.contains(sample.language));
        assert!(keys.insert((sample.language, sample.size)));
        assert!(
            sample.revision.len() == 40 && sample.revision.bytes().all(|b| b.is_ascii_hexdigit())
        );
        let kib = 1024;
        let range = match sample.size {
            "small" => kib..4 * kib,
            "medium" => 6 * kib..18 * kib,
            "large" => 20 * kib..100 * kib,
            _ => panic!("unknown size"),
        };
        assert!(range.contains(&sample.bytes), "{sample:?}");
    }
    assert_eq!(keys.len(), languages.len() * 3);
}

fn check<L: Language + Default>(source: &str, semantic: bool)
where
    L::Error: Debug,
{
    let mut language = L::default();
    let mut pipeline = Pipeline::<L>::new(source);
    let TokenStreams::Zed {
        captures,
        semantic: overlay,
    } = pipeline.collect(Mode::SyntaxOnly)
    else {
        panic!("expected the Zed projection")
    };
    assert!(!captures.is_empty());
    assert!(overlay.is_empty());
    let TokenStreams::Vscode {
        syntax,
        semantic: overlay,
    } = pipeline.collect_vscode()
    else {
        panic!("expected the VS Code projection")
    };
    assert!(overlay.is_empty());
    let doc =
        tokenize_with_syntax(&mut language, source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap();
    assert!(syntax.runs().len() > 0);
    assert!(syntax.runs().eq(doc.vscode_syntax().unwrap().runs()));

    let composed = pipeline.compose();
    let highlighted = pipeline.highlight();
    assert_eq!(highlighted.tokens().mode(), Mode::SyntaxOnly);
    assert!(captures.is_sorted_by_key(|c| (c.range.start, std::cmp::Reverse(c.range.end))));
    assert_eq!(highlighted.tokens().captures(), Some(captures.as_slice()));
    assert_eq!(highlighted.tokens().syntax_mode(), Some(SyntaxMode::Zed));
    assert!(highlighted.tokens().semantic_tokens().is_empty());
    assert_eq!(composed.spans(), highlighted.styled().spans());
    let html = render_html(&composed);
    assert_eq!(html, pipeline.e2e());
    assert_eq!(html, pipeline.highlight_html());

    if semantic {
        let reference = tokenize(&mut language, source, Mode::SemanticOnly).unwrap();
        assert!(!reference.semantic_tokens().is_empty());
        let combined = tokenize(&mut language, source, Mode::Combined).unwrap();
        assert_eq!(combined.semantic_tokens(), reference.semantic_tokens());
        for mode in [Mode::Combined, Mode::SemanticOnly] {
            let streams = pipeline.collect(mode);
            if let TokenStreams::Zed { captures, .. } = &streams {
                assert!(
                    captures.is_sorted_by_key(|c| (c.range.start, std::cmp::Reverse(c.range.end)))
                );
            }
            let mut collected = streams.into_semantic_tokens();
            collected.sort_by_key(|t| t.range.start);
            assert_eq!(collected, reference.semantic_tokens());
        }
    }
}

// All three Dart and Go inputs are in the repository.
macro_rules! corpus_test {
    (dart, $test:item) => {
        $test
    };
    (go, $test:item) => {
        $test
    };
    ($id:ident, $test:item) => {
        #[ignore = "run the fetch_corpus example first"]
        $test
    };
}

macro_rules! register {
    ($($(#[$attr:meta])* $id:ident: $adapter:ty, $profile:ident;)*) => {
        $(
            $(#[$attr])*
            corpus_test! {
                $id,
                #[test]
                fn $id() {
                    for sample in samples().filter(|s| s.language == stringify!($id)) {
                        eprintln!("checking {} {}", sample.language, sample.size);
                        check::<$adapter>(&sample.read(), stringify!($profile) == "semantic");
                    }
                }
            }
        )*
    };
}
support::languages!(register);

#[cfg(all(feature = "rust", feature = "toml"))]
#[path = "../benches/support/fences.rs"]
mod fences;

#[cfg(all(feature = "rust", feature = "toml"))]
#[test]
#[ignore = "run the fetch_corpus example first"]
fn markdown_fences() {
    let mut markdown = fences::markdown();
    for sample in samples().filter(|sample| sample.language == "markdown") {
        let source = sample.read();
        let doc = markdown.highlight_document(&source).unwrap();
        assert!(doc.layers().len() > 1);
        assert!(
            doc.layers()
                .iter()
                .all(|layer| layer.tokens().mode() == Mode::SyntaxOnly)
        );
    }
}
