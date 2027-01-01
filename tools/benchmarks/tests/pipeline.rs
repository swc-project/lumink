#[path = "../benches/support/pipeline.rs"]
mod benchmark;
#[path = "../benches/support/catalog.rs"]
mod catalog;
#[path = "../corpus.rs"]
mod corpus;
#[cfg(all(feature = "rust", feature = "toml"))]
#[path = "../benches/support/fences.rs"]
mod fences;

use benchmark::Pipeline;
use lumink_core::{
    Language, Mode, SyntaxMode, TokenStreams, render_html, tokenize, tokenize_with_syntax,
};
use std::fmt::Debug;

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

fn input(language: &str) -> &'static str {
    macro_rules! fixture {
        ($lang:literal, $file:literal) => {
            include_str!(concat!(
                "../../../tests/languages/",
                $lang,
                "/inputs/",
                $file
            ))
        };
    }
    match language {
        "dart" => fixture!("dart", "expressions/modern.dart"),
        "go" => fixture!("go", "examples/representative.go"),
        "yaml" => fixture!("yaml", "expressions/collections.yaml"),
        "graphql" => fixture!("graphql", "examples/query.graphql"),
        "lua" => fixture!("lua", "examples/representative.lua"),
        "php" => fixture!("php", "examples/representative.php"),
        "python" => fixture!("python", "examples/edges.py"),
        "rust" => fixture!("rust", "examples/realistic.rs"),
        "toml" => fixture!("toml", "examples/representative.toml"),
        "typescript" => fixture!("typescript", "resolution/bindings.ts"),
        "tsx" => fixture!("typescript", "variants/sample.tsx"),
        "javascript" => fixture!("typescript", "variants/sample.js"),
        "jsx" => fixture!("typescript", "variants/sample.jsx"),
        "markdown" => fixture!("markdown", "blocks/fenced-code-info.md"),
        "json" => fixture!("json", "examples/sample.json"),
        "jsonc" => fixture!("json", "examples/sample.jsonc"),
        _ => {
            corpus::samples()
                .find(|s| s.language == language && s.size == "snippet")
                .unwrap_or_else(|| panic!("missing offline input for {language}"))
                .source
        }
    }
}

macro_rules! register {
    ($($(#[$attr:meta])* $id:ident: $adapter:ty, $profile:ident;)*) => {
        $(
            $(#[$attr])*
            #[test]
            fn $id() {
                let semantic = stringify!($profile) == "semantic";
                let language = stringify!($id).replace('_', "-");
                check_profile::<$adapter>(&language, semantic);
                check::<$adapter>(input(&language), semantic);
            }
        )*
    };
}
catalog::languages!(register);

#[cfg(all(feature = "rust", feature = "toml"))]
#[test]
fn markdown_fences() {
    let mut markdown = fences::markdown();
    let doc = markdown.highlight_document(input("markdown")).unwrap();
    assert!(doc.layers().len() > 1);
    assert!(
        doc.layers()
            .iter()
            .all(|layer| layer.tokens().mode() == Mode::SyntaxOnly)
    );
}
