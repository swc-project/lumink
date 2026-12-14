//! Measure PHP syntax and mixed-template growth through the public collector.

use gungraun::{
    Callgrind, Dhat, DhatMetric, EventKind, LibraryBenchmarkConfig, library_benchmark,
    library_benchmark_group, main,
};
use lumink_core::{Language, Mode, TokenStreams};
use lumink_language_php::Php;
use std::{fmt::Write, hint::black_box};

enum Case {
    Fixture,
    Templates(usize),
}

impl Case {
    fn source(self) -> &'static str {
        let Self::Templates(count) = self else {
            return include_str!("../../../languages/php/tests/inputs/realistic.php");
        };
        let mut source = String::new();
        for index in 0..count {
            writeln!(source, "<?php function item_{index}(string $value): string {{ return $value . '😀'; }} ?>\n<article class=\"item\"><?= item_{index}('café') ?></article>").unwrap();
        }
        Box::leak(source.into_boxed_str())
    }
}

#[library_benchmark]
#[bench::fixture(Case::Fixture.source())]
#[bench::templates_128(Case::Templates(128).source())]
#[bench::templates_512(Case::Templates(512).source())]
#[bench::templates_2048(Case::Templates(2048).source())]
fn zed(source: &str) -> TokenStreams {
    black_box(
        Php.collect_tokens(black_box(source), Mode::Combined)
            .unwrap(),
    )
}

#[library_benchmark]
#[bench::fixture(Case::Fixture.source())]
#[bench::templates_128(Case::Templates(128).source())]
#[bench::templates_512(Case::Templates(512).source())]
#[bench::templates_2048(Case::Templates(2048).source())]
fn vscode(source: &str) -> TokenStreams {
    black_box(
        Php.collect_vscode_tokens(black_box(source), Mode::Combined)
            .unwrap()
            .unwrap(),
    )
}

library_benchmark_group!(name = projections, benchmarks = [zed, vscode]);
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
