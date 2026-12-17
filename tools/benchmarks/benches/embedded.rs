//! Additional Markdown measurement with registered fence languages.

#[path = "../corpus.rs"]
mod corpus;

use gungraun::{
    Callgrind, Dhat, DhatMetric, EventKind, LibraryBenchmarkConfig, library_benchmark,
    library_benchmark_group, main,
};
use lumink_core::{EmbeddedDocument, EmbeddedHighlighter};
use std::hint::black_box;

#[path = "support/fences.rs"]
mod fences;

struct Input {
    source: &'static str,
    embedded: EmbeddedHighlighter<'static>,
}

fn input(size: &str) -> &'static mut Input {
    let sample = corpus::samples()
        .find(|s| s.language == "markdown" && s.size == size)
        .unwrap();
    let source = sample.read().leak();
    let mut embedded = fences::markdown();
    assert!(embedded.highlight_document(source).unwrap().layers().len() > 1);
    Box::leak(Box::new(Input { source, embedded }))
}

#[inline(never)]
fn highlight(input: &mut Input) -> EmbeddedDocument<'static> {
    input
        .embedded
        .highlight_document(black_box(input.source))
        .unwrap()
}

#[library_benchmark]
#[bench::small(input("small"))]
#[bench::medium(input("medium"))]
#[bench::large(input("large"))]
fn with_fences(input: &mut Input) -> EmbeddedDocument<'static> {
    highlight(input)
}

library_benchmark_group!(name = markdown, benchmarks = [with_fences]);
main!(
    config = LibraryBenchmarkConfig::default()
        .tool(Callgrind::with_args(["--branch-sim=no", "--cache-sim=no"]).format([EventKind::Ir]))
        .tool(Dhat::default().format([
            DhatMetric::TotalBytes,
            DhatMetric::TotalBlocks,
            DhatMetric::AtTGmaxBytes
        ])),
    library_benchmark_groups = [markdown]
);
