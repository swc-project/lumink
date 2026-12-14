//! Compare native Rust analysis and the selected local syntax projection.

use std::{fmt::Write, hint::black_box};

use gungraun::{
    Callgrind, Dhat, DhatMetric, EventKind, LibraryBenchmarkConfig, library_benchmark,
    library_benchmark_group, main,
};
use lumink_core::{Language, Mode, SemanticToken, TokenStreams};
use lumink_language_rust::Rust;

fn fixture() -> &'static str {
    include_str!("../../../languages/rust/tests/inputs/realistic.rs")
}

fn declarations(count: usize) -> &'static str {
    let mut source = String::new();
    for index in 0..count {
        writeln!(
            source,
            "mod item_{index} {{
    pub struct Record {{ pub field: u32 }}
    pub fn update(mut value: Record) -> Record {{ value.field += 1; value }}
    pub fn run(value: Record) -> u32 {{ let result = update(value); result.field }}
}}"
        )
        .unwrap();
    }
    // Input construction and destruction stay outside the measured function.
    Box::leak(source.into_boxed_str())
}

// Keep measured work behind a non-inlined call when fat LTO optimizes the
// generated entry wrapper. Returned output is destroyed outside measurement.
#[inline(never)]
fn collect_zed(source: &str) -> TokenStreams {
    black_box(
        Rust.collect_tokens(black_box(source), Mode::Combined)
            .unwrap(),
    )
}

#[inline(never)]
fn collect_textmate(source: &str) -> TokenStreams {
    black_box(
        Rust.collect_vscode_tokens(black_box(source), Mode::Combined)
            .unwrap()
            .unwrap(),
    )
}

#[inline(never)]
fn collect_semantic(source: &str) -> Vec<SemanticToken> {
    black_box(Rust.collect_semantic_tokens(black_box(source)).unwrap())
}

#[library_benchmark]
#[bench::fixture(fixture())]
#[bench::declarations_64(declarations(64))]
#[bench::declarations_256(declarations(256))]
#[bench::declarations_1024(declarations(1024))]
fn zed(source: &str) -> TokenStreams {
    collect_zed(source)
}

#[library_benchmark]
#[bench::fixture(fixture())]
#[bench::declarations_64(declarations(64))]
#[bench::declarations_256(declarations(256))]
#[bench::declarations_1024(declarations(1024))]
fn textmate(source: &str) -> TokenStreams {
    collect_textmate(source)
}

#[library_benchmark]
#[bench::fixture(fixture())]
#[bench::declarations_64(declarations(64))]
#[bench::declarations_256(declarations(256))]
#[bench::declarations_1024(declarations(1024))]
fn semantic(source: &str) -> Vec<SemanticToken> {
    collect_semantic(source)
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
