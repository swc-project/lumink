//! Measure parser events and each complete YAML highlighting projection.

use std::{fmt::Write, hint::black_box};

use gungraun::{
    Callgrind, Dhat, DhatMetric, EventKind, LibraryBenchmarkConfig, library_benchmark,
    library_benchmark_group, main,
};
use lumink_core::{Language, Mode, TokenStreams};
use lumink_language_yaml::{Yaml, parser};

const FIXTURE: &str = include_str!("../../../languages/yaml/tests/inputs/collections.yaml");
// Kubernetes v1.37.4, The Kubernetes Authors, Apache-2.0.
// https://github.com/kubernetes/kubernetes/blob/f1f5c455cad34a306c94bf844cc68f5feb1ee861/test/e2e/testing-manifests/storage-csi/hostpath/hostpath/csi-hostpath-plugin.yaml
// SHA-256 c04e3c63bb1b54c592a484ab5e4d9ab02980264534e9d6dc6fd17af71c5060d3
const KUBERNETES: &str = include_str!("../fixtures/yaml/csi-hostpath-plugin.yaml");

fn packages(count: usize) -> &'static str {
    let mut source = String::from("packages:\n");
    for index in 0..count {
        writeln!(
            source,
            "  'pkg-{index}@1.0.0':\n    resolution: {{integrity: sha512-{index}}}\n    dependencies:\n      shared: 1.0.0"
        )
        .unwrap();
    }
    Box::leak(source.into_boxed_str())
}

#[library_benchmark]
#[bench::fixture(FIXTURE)]
#[bench::kubernetes(KUBERNETES)]
#[bench::packages_128(packages(128))]
#[bench::packages_512(packages(512))]
#[bench::packages_2048(packages(2048))]
fn events(source: &str) {
    parser::parse(black_box(source), &mut |event| {
        black_box(event);
    });
}

#[library_benchmark]
#[bench::fixture(FIXTURE)]
#[bench::kubernetes(KUBERNETES)]
#[bench::packages_128(packages(128))]
#[bench::packages_512(packages(512))]
#[bench::packages_2048(packages(2048))]
fn zed(source: &str) -> TokenStreams {
    black_box(
        Yaml.collect_tokens(black_box(source), Mode::Combined)
            .unwrap(),
    )
}

#[library_benchmark]
#[bench::fixture(FIXTURE)]
#[bench::kubernetes(KUBERNETES)]
#[bench::packages_128(packages(128))]
#[bench::packages_512(packages(512))]
#[bench::packages_2048(packages(2048))]
fn vscode(source: &str) -> TokenStreams {
    black_box(
        Yaml.collect_vscode_tokens(black_box(source), Mode::Combined)
            .unwrap()
            .unwrap(),
    )
}

library_benchmark_group!(name = yaml, benchmarks = [events, zed, vscode]);
main!(
    config = LibraryBenchmarkConfig::default()
        .tool(Callgrind::with_args(["--branch-sim=no", "--cache-sim=no"]).format([EventKind::Ir]))
        .tool(Dhat::default().format([
            DhatMetric::TotalBytes,
            DhatMetric::TotalBlocks,
            DhatMetric::AtTGmaxBytes
        ])),
    library_benchmark_groups = [yaml]
);
