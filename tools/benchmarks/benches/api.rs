//! Compare manual orchestration with the high-level API on identical inputs.

use std::hint::black_box;

use gungraun::{
    Callgrind, Dhat, DhatMetric, EventKind, LibraryBenchmarkConfig, library_benchmark,
    library_benchmark_group, main,
};
use lumink_core::{
    ColorPatch, HighlightedDocument, Highlighter, Language, Mode, PreparedTheme, Selector,
    StylePatch, StyledDocument, SyntaxMode, Theme, TokenizedDocument, VscodeSelector,
    tokenize_with_syntax,
};
use lumink_language_typescript::TypeScript;

#[expect(
    dead_code,
    reason = "Reuse the shared input factory without the other benchmark groups"
)]
mod support;
use support::Case;

struct Input {
    source: &'static str,
    language: TypeScript,
    theme: PreparedTheme<'static>,
    highlighter: Highlighter<TypeScript>,
}

fn input(case: Case, syntax: SyntaxMode) -> &'static mut Input {
    let language = TypeScript::default();
    let mut theme = Theme {
        semantic_rules: vec![(
            Selector::parse("*.declaration").unwrap(),
            StylePatch {
                bold: Some(true),
                ..StylePatch::default()
            },
        )],
        ..Theme::default()
    };
    match syntax {
        SyntaxMode::Zed => {
            for (index, &name) in language.metadata().capture_names.iter().enumerate() {
                theme.styles.insert(
                    name,
                    StylePatch {
                        foreground: ColorPatch::Set([index as u8, 128, 192, 255]),
                        ..StylePatch::default()
                    },
                );
            }
        }
        SyntaxMode::Vscode => {
            theme.vscode_syntax = Some(vec![
                (
                    VscodeSelector::parse("source.ts").unwrap(),
                    StylePatch {
                        foreground: ColorPatch::Set([128, 192, 224, 255]),
                        ..StylePatch::default()
                    },
                ),
                (
                    VscodeSelector::parse("entity.name.function.ts").unwrap(),
                    StylePatch {
                        italic: Some(true),
                        ..StylePatch::default()
                    },
                ),
            ]);
        }
    }
    Box::leak(Box::new(Input {
        source: case.source(),
        theme: theme.prepare(language.metadata()),
        highlighter: Highlighter::with_mode(TypeScript::default(), &theme, Mode::Combined).unwrap(),
        language,
    }))
}

#[library_benchmark]
#[bench::zed_fixture(input(Case::Semantic, SyntaxMode::Zed))]
#[bench::zed_128(input(Case::Declarations(128), SyntaxMode::Zed))]
#[bench::zed_512(input(Case::Declarations(512), SyntaxMode::Zed))]
#[bench::textmate_fixture(input(Case::Semantic, SyntaxMode::Vscode))]
#[bench::textmate_128(input(Case::Declarations(128), SyntaxMode::Vscode))]
#[bench::textmate_512(input(Case::Declarations(512), SyntaxMode::Vscode))]
fn manual(input: &mut Input) -> (TokenizedDocument<'static>, StyledDocument<'static>) {
    let tokens = tokenize_with_syntax(
        &mut input.language,
        black_box(input.source),
        Mode::Combined,
        input.theme.syntax_mode(),
    )
    .unwrap();
    let styled = input.theme.compose_document(&tokens).unwrap();
    black_box((tokens, styled))
}

#[library_benchmark]
#[bench::zed_fixture(input(Case::Semantic, SyntaxMode::Zed))]
#[bench::zed_128(input(Case::Declarations(128), SyntaxMode::Zed))]
#[bench::zed_512(input(Case::Declarations(512), SyntaxMode::Zed))]
#[bench::textmate_fixture(input(Case::Semantic, SyntaxMode::Vscode))]
#[bench::textmate_128(input(Case::Declarations(128), SyntaxMode::Vscode))]
#[bench::textmate_512(input(Case::Declarations(512), SyntaxMode::Vscode))]
fn high_level(input: &mut Input) -> HighlightedDocument<'static> {
    black_box(
        input
            .highlighter
            .highlight(black_box(input.source))
            .unwrap(),
    )
}

library_benchmark_group!(name = orchestration, benchmarks = [manual, high_level]);
main!(
    config = LibraryBenchmarkConfig::default()
        .tool(Callgrind::with_args(["--branch-sim=no", "--cache-sim=no"]).format([EventKind::Ir]))
        .tool(Dhat::default().format([
            DhatMetric::TotalBytes,
            DhatMetric::TotalBlocks,
            DhatMetric::AtTGmaxBytes
        ])),
    library_benchmark_groups = [orchestration]
);
