//! Compare the selected syntax and semantic-only projections on the same inputs.

use std::hint::black_box;

use gungraun::{
    Callgrind, Dhat, DhatMetric, EventKind, LibraryBenchmarkConfig, library_benchmark,
    library_benchmark_group, main,
};
use lumink_core::{Language, Mode, SemanticToken, TokenStreams};
use lumink_language_typescript::TypeScript;

#[expect(
    dead_code,
    reason = "Reuse the shared input factory without the other benchmark groups"
)]
mod support;
use support::Case;

#[library_benchmark]
#[bench::fixture(Case::Semantic.source())]
#[bench::declarations_128(Case::Declarations(128).source())]
#[bench::declarations_512(Case::Declarations(512).source())]
#[bench::declarations_2048(Case::Declarations(2048).source())]
fn zed(source: &str) -> TokenStreams {
    black_box(
        TypeScript::default()
            .collect_tokens(black_box(source), Mode::Combined)
            .unwrap(),
    )
}

#[library_benchmark]
#[bench::fixture(Case::Semantic.source())]
#[bench::declarations_128(Case::Declarations(128).source())]
#[bench::declarations_512(Case::Declarations(512).source())]
#[bench::declarations_2048(Case::Declarations(2048).source())]
fn textmate(source: &str) -> TokenStreams {
    black_box(
        TypeScript::default()
            .collect_vscode_tokens(black_box(source), Mode::Combined)
            .unwrap()
            .unwrap(),
    )
}

#[library_benchmark]
#[bench::fixture(Case::Semantic.source())]
#[bench::declarations_128(Case::Declarations(128).source())]
#[bench::declarations_512(Case::Declarations(512).source())]
#[bench::declarations_2048(Case::Declarations(2048).source())]
fn semantic(source: &str) -> Vec<SemanticToken> {
    let mut language = TypeScript::default();
    let tokens = language.collect_semantic_tokens(black_box(source)).unwrap();
    black_box(tokens)
}

library_benchmark_group!(name = projections, benchmarks = [zed, textmate, semantic]);
main!(
    config = LibraryBenchmarkConfig::default()
        .tool(Callgrind::with_args(["--branch-sim=no", "--cache-sim=no"]).format([EventKind::Ir]))
        .tool(Dhat::default().format([
            DhatMetric::TotalBytes,
            DhatMetric::TotalBlocks,
            DhatMetric::AtTGmaxBytes
        ])),
    library_benchmark_groups = [projections]
);
