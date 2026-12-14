//! Go's selected projections on declaration, pointer and comment-link growth.

use std::fmt::Write;
use std::hint::black_box;

use gungraun::{
    Callgrind, Dhat, DhatMetric, EventKind, LibraryBenchmarkConfig, library_benchmark,
    library_benchmark_group, main,
};
use lumink_core::{Language, Mode, SemanticToken, TokenStreams};
use lumink_language_go::Go;

enum Case {
    Fixture,
    Declarations(usize),
    Pointers(usize),
    DocLinks(usize),
}

impl Case {
    fn source(self) -> &'static str {
        let source = match self {
            Self::Fixture => {
                return include_str!("../../../languages/go/tests/inputs/workqueue.go");
            }
            Self::Declarations(count) => declarations(count),
            Self::Pointers(count) => pointers(count),
            Self::DocLinks(count) => doc_links(count),
        };
        // Input generation and its destruction stay outside the measured call.
        Box::leak(source.into_boxed_str())
    }
}

fn declarations(count: usize) -> String {
    let mut source = String::from("package collection\n");
    for index in 0..count {
        writeln!(
            source,
            "type Item{index}[T any] struct {{ Value T }}
func (item *Item{index}[T]) Get() T {{ return item.Value }}
func use{index}(item Item{index}[int]) int {{
    value := item.Get()
    return value + item.Value
}}"
        )
        .unwrap();
    }
    source
}

fn pointers(count: usize) -> String {
    let mut source = String::from("package collection\ntype Item[T any] struct { Value T }\n");
    for index in 0..count {
        writeln!(
            source,
            "func convert{index}(value ****************Item[int]) ****************Item[int] {{
    _ = new(Item[int])
    return (****************Item[int])(value)
}}"
        )
        .unwrap();
    }
    source
}

fn doc_links(count: usize) -> String {
    let mut source = String::from("package collection\n// ");
    for _ in 0..count {
        source.push_str("[Item]: words ");
    }
    source.push_str("\ntype Item struct{}\n");
    source
}

// Keep dispatch outside the profiler's entry-toggle wrapper under fat LTO.
#[inline(never)]
fn collect_zed(source: &str) -> TokenStreams {
    Go.collect_tokens(black_box(source), Mode::Combined)
        .unwrap()
}

#[inline(never)]
fn collect_textmate(source: &str) -> TokenStreams {
    Go.collect_vscode_tokens(black_box(source), Mode::Combined)
        .unwrap()
        .unwrap()
}

#[inline(never)]
fn collect_semantic(source: &str) -> Vec<SemanticToken> {
    Go.collect_semantic_tokens(black_box(source)).unwrap()
}

#[library_benchmark]
#[bench::fixture(Case::Fixture.source())]
#[bench::declarations_64(Case::Declarations(64).source())]
#[bench::declarations_256(Case::Declarations(256).source())]
#[bench::declarations_1024(Case::Declarations(1024).source())]
#[bench::pointers_64(Case::Pointers(64).source())]
#[bench::pointers_256(Case::Pointers(256).source())]
#[bench::pointers_1024(Case::Pointers(1024).source())]
fn zed(source: &str) -> TokenStreams {
    black_box(collect_zed(source))
}

#[library_benchmark]
#[bench::fixture(Case::Fixture.source())]
#[bench::declarations_64(Case::Declarations(64).source())]
#[bench::declarations_256(Case::Declarations(256).source())]
#[bench::declarations_1024(Case::Declarations(1024).source())]
#[bench::pointers_64(Case::Pointers(64).source())]
#[bench::pointers_256(Case::Pointers(256).source())]
#[bench::pointers_1024(Case::Pointers(1024).source())]
fn textmate(source: &str) -> TokenStreams {
    black_box(collect_textmate(source))
}

#[library_benchmark]
#[bench::fixture(Case::Fixture.source())]
#[bench::declarations_64(Case::Declarations(64).source())]
#[bench::declarations_256(Case::Declarations(256).source())]
#[bench::declarations_1024(Case::Declarations(1024).source())]
#[bench::pointers_64(Case::Pointers(64).source())]
#[bench::pointers_256(Case::Pointers(256).source())]
#[bench::pointers_1024(Case::Pointers(1024).source())]
fn semantic(source: &str) -> Vec<SemanticToken> {
    black_box(collect_semantic(source))
}

#[library_benchmark]
#[bench::links_256(Case::DocLinks(256).source())]
#[bench::links_1024(Case::DocLinks(1024).source())]
#[bench::links_4096(Case::DocLinks(4096).source())]
fn comment_links(source: &str) -> Vec<SemanticToken> {
    black_box(collect_semantic(source))
}

library_benchmark_group!(
    name = projections,
    benchmarks = [zed, textmate, semantic, comment_links]
);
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
