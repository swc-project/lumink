//! Compare independent semantics and selected Python syntax on identical inputs.

use std::fmt::Write;
use std::hint::black_box;

use gungraun::{
    Callgrind, Dhat, DhatMetric, EventKind, LibraryBenchmarkConfig, library_benchmark,
    library_benchmark_group, main,
};
use lumink_core::{Language, Mode, SemanticToken, TokenStreams};
use lumink_language_python::Python;

const FIXTURE: &str = include_str!("../../../languages/python/tests/inputs/queue.py");

fn declarations(count: usize) -> &'static str {
    let mut source = String::new();
    for index in 0..count {
        writeln!(
            source,
            "class Box{index}:\n    def __init__(self, value: int):\n        self.value = value\n    def read(self) -> int:\n        return self.value\nitem{index} = Box{index}({index})\nresult{index} = item{index}.read()\n"
        )
        .unwrap();
    }
    Box::leak(source.into_boxed_str())
}

// Keep the measured work behind a call even when fat LTO specializes dispatch.
#[inline(never)]
fn collect_zed(source: &str) -> TokenStreams {
    Python.collect_tokens(source, Mode::Combined).unwrap()
}

#[inline(never)]
fn collect_textmate(source: &str) -> TokenStreams {
    Python
        .collect_vscode_tokens(source, Mode::Combined)
        .unwrap()
        .unwrap()
}

#[inline(never)]
fn collect_semantic(source: &str) -> Vec<SemanticToken> {
    Python.collect_semantic_tokens(source).unwrap()
}

#[library_benchmark]
#[bench::fixture(FIXTURE)]
#[bench::declarations_32(declarations(32))]
#[bench::declarations_128(declarations(128))]
#[bench::declarations_512(declarations(512))]
fn zed(source: &str) -> TokenStreams {
    black_box(collect_zed(black_box(source)))
}

#[library_benchmark]
#[bench::fixture(FIXTURE)]
#[bench::declarations_32(declarations(32))]
#[bench::declarations_128(declarations(128))]
#[bench::declarations_512(declarations(512))]
fn textmate(source: &str) -> TokenStreams {
    black_box(collect_textmate(black_box(source)))
}

#[library_benchmark]
#[bench::fixture(FIXTURE)]
#[bench::declarations_32(declarations(32))]
#[bench::declarations_128(declarations(128))]
#[bench::declarations_512(declarations(512))]
fn semantic(source: &str) -> Vec<SemanticToken> {
    black_box(collect_semantic(black_box(source)))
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
