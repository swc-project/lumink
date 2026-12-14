//! Measure TOML's selected projections over entries and document-comment growth.

use std::fmt::Write;
use std::hint::black_box;

use gungraun::{
    Callgrind, Dhat, DhatMetric, EventKind, LibraryBenchmarkConfig, library_benchmark,
    library_benchmark_group, main,
};
use lumink_core::{Language, Mode, SemanticToken, TokenStreams};
use lumink_language_toml::Toml;

enum Case {
    Manifest,
    Entries(usize),
    Comments(usize),
}

impl Case {
    fn source(self) -> &'static str {
        let source = match self {
            Self::Manifest => {
                return include_str!("../../../languages/toml/tests/inputs/cargo-project.toml");
            }
            Self::Entries(count) => {
                let mut source = String::new();
                for index in 0..count {
                    writeln!(
                        source,
                        "key{index} = [1, 2, \"escaped\\n\\u03BB\", {{ flag = true }}]"
                    )
                    .unwrap();
                }
                source
            }
            Self::Comments(count) => {
                let mut source = "# document comment\n".repeat(count);
                source.push_str("#:schema ./schema.json\n\nkey = true\n");
                source
            }
        };
        Box::leak(source.into_boxed_str())
    }
}

#[inline(never)]
fn collect_zed(source: &str) -> TokenStreams {
    Toml.collect_tokens(source, Mode::Combined).unwrap()
}

#[inline(never)]
fn collect_textmate(source: &str) -> TokenStreams {
    Toml.collect_vscode_tokens(source, Mode::Combined)
        .unwrap()
        .unwrap()
}

#[inline(never)]
fn collect_semantic(source: &str) -> Vec<SemanticToken> {
    Toml.collect_semantic_tokens(source).unwrap()
}

#[library_benchmark]
#[bench::manifest(Case::Manifest.source())]
#[bench::entries_128(Case::Entries(128).source())]
#[bench::entries_512(Case::Entries(512).source())]
#[bench::entries_2048(Case::Entries(2048).source())]
#[bench::comments_128(Case::Comments(128).source())]
#[bench::comments_512(Case::Comments(512).source())]
#[bench::comments_2048(Case::Comments(2048).source())]
fn zed(source: &str) -> TokenStreams {
    black_box(collect_zed(black_box(source)))
}

#[library_benchmark]
#[bench::manifest(Case::Manifest.source())]
#[bench::entries_128(Case::Entries(128).source())]
#[bench::entries_512(Case::Entries(512).source())]
#[bench::entries_2048(Case::Entries(2048).source())]
#[bench::comments_128(Case::Comments(128).source())]
#[bench::comments_512(Case::Comments(512).source())]
#[bench::comments_2048(Case::Comments(2048).source())]
fn textmate(source: &str) -> TokenStreams {
    black_box(collect_textmate(black_box(source)))
}

#[library_benchmark]
#[bench::manifest(Case::Manifest.source())]
#[bench::entries_128(Case::Entries(128).source())]
#[bench::entries_512(Case::Entries(512).source())]
#[bench::entries_2048(Case::Entries(2048).source())]
#[bench::comments_128(Case::Comments(128).source())]
#[bench::comments_512(Case::Comments(512).source())]
#[bench::comments_2048(Case::Comments(2048).source())]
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
