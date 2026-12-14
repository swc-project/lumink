//! Measure Lua's selected collection paths and growing documentation workloads.

use std::fmt::Write;
use std::hint::black_box;

use gungraun::{
    Callgrind, Dhat, DhatMetric, EventKind, LibraryBenchmarkConfig, library_benchmark,
    library_benchmark_group, main,
};
use lumink_core::{Language, Mode, SemanticToken, TokenStreams};
use lumink_language_lua::Lua;

fn fixture() -> &'static str {
    include_str!("../../../languages/lua/tests/inputs/realistic.lua")
}

fn declarations(count: usize) -> &'static str {
    let mut source = String::new();
    for index in 0..count {
        writeln!(source, "---@class Item{index}\n---@field run fun(): Item{index}\nlocal item{index} = {{}}\nfunction item{index}:run() return self end\nlocal result{index} = item{index}:run()\nresult{index}.run()\n").unwrap();
    }
    source.leak()
}

fn plain(count: usize) -> &'static str {
    let mut source = String::new();
    for index in 0..count {
        writeln!(source, "do local value{index} = {{ run = function(input) return input end }}; local selected{index} = value{index}.run; selected{index}(value{index}) end").unwrap();
    }
    source.leak()
}

#[inline(never)]
fn collect_zed(source: &str) -> TokenStreams {
    Lua::default()
        .collect_tokens(black_box(source), Mode::Combined)
        .unwrap()
}

#[inline(never)]
fn collect_textmate(source: &str) -> TokenStreams {
    Lua::default()
        .collect_vscode_tokens(black_box(source), Mode::Combined)
        .unwrap()
        .unwrap()
}

#[inline(never)]
fn collect_semantic(source: &str) -> Vec<SemanticToken> {
    Lua::default()
        .collect_semantic_tokens(black_box(source))
        .unwrap()
}

#[library_benchmark]
#[bench::fixture(fixture())]
#[bench::plain_64(plain(64))]
#[bench::plain_256(plain(256))]
#[bench::plain_1024(plain(1024))]
#[bench::declarations_64(declarations(64))]
#[bench::declarations_256(declarations(256))]
#[bench::declarations_1024(declarations(1024))]
fn zed(source: &str) -> TokenStreams {
    black_box(collect_zed(source))
}

#[library_benchmark]
#[bench::fixture(fixture())]
#[bench::plain_64(plain(64))]
#[bench::plain_256(plain(256))]
#[bench::plain_1024(plain(1024))]
#[bench::declarations_64(declarations(64))]
#[bench::declarations_256(declarations(256))]
#[bench::declarations_1024(declarations(1024))]
fn textmate(source: &str) -> TokenStreams {
    black_box(collect_textmate(source))
}

#[library_benchmark]
#[bench::fixture(fixture())]
#[bench::plain_64(plain(64))]
#[bench::plain_256(plain(256))]
#[bench::plain_1024(plain(1024))]
#[bench::declarations_64(declarations(64))]
#[bench::declarations_256(declarations(256))]
#[bench::declarations_1024(declarations(1024))]
fn semantic(source: &str) -> Vec<SemanticToken> {
    black_box(collect_semantic(source))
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
