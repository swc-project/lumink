//! Measure selected GraphQL syntax projection through the public collector.

use gungraun::{
    Callgrind, Dhat, DhatMetric, EventKind, LibraryBenchmarkConfig, library_benchmark,
    library_benchmark_group, main,
};
use lumink_core::{Language, Mode, TokenStreams};
use lumink_language_graphql::Graphql;
use std::{fmt::Write, hint::black_box};

enum Case {
    Fixture,
    Operations(usize),
}
impl Case {
    fn source(self) -> &'static str {
        let Self::Operations(count) = self else {
            return include_str!("../../../languages/graphql/tests/inputs/catalog.graphql");
        };
        let mut source = String::new();
        for index in 0..count {
            writeln!(source, "query Item_{index}($id: ID!, $active: Boolean = true) {{\n  item(id: $id, filter: {{active: $active, title: \"café😀\"}}) {{ id name ...Details_{index} }}\n}}\nfragment Details_{index} on Item {{ title }}").unwrap();
        }
        Box::leak(source.into_boxed_str())
    }
}

#[library_benchmark]
#[bench::fixture(Case::Fixture.source())]
#[bench::operations_128(Case::Operations(128).source())]
#[bench::operations_512(Case::Operations(512).source())]
#[bench::operations_2048(Case::Operations(2048).source())]
fn zed(source: &str) -> TokenStreams {
    black_box(
        Graphql
            .collect_tokens(black_box(source), Mode::Combined)
            .unwrap(),
    )
}

#[library_benchmark]
#[bench::fixture(Case::Fixture.source())]
#[bench::operations_128(Case::Operations(128).source())]
#[bench::operations_512(Case::Operations(512).source())]
#[bench::operations_2048(Case::Operations(2048).source())]
fn vscode(source: &str) -> TokenStreams {
    black_box(
        Graphql
            .collect_vscode_tokens(black_box(source), Mode::Combined)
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
