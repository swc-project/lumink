//! Criterion cases for CodSpeed. They time the same operations as wall_time.

// These targets read the embedded inputs, not the input cache.
#[allow(dead_code)]
#[path = "../../corpus.rs"]
mod corpus;
#[path = "../support/pipeline.rs"]
mod pipeline;

// `INPUTS` gives the source of each sample. The build script embeds it.
include!(concat!(env!("OUT_DIR"), "/inputs.rs"));

use criterion::{BenchmarkId, Criterion, Throughput};
use lumink_core::{Language, Mode};
use pipeline::Pipeline;
use std::{env::consts::ARCH, fmt::Debug, time::Duration};

pub fn config() -> Criterion {
    Criterion::default()
        .warm_up_time(Duration::from_secs(1))
        .measurement_time(Duration::from_secs(2))
}

/// Measures the small, medium and large samples of one corpus language.
///
/// CodSpeed shows only the last `::` segment in GitHub reports. Passing the
/// architecture as a parameter keeps the full case name visible as
/// `<language>/<size>/<operation>[<arch>]`.
pub fn bench<L: Language + Default>(c: &mut Criterion, language: &str)
where
    L::Error: Debug,
{
    // The corpus tests check the same profile for each adapter.
    let metadata = L::default().metadata();
    let semantic =
        metadata.modes.contains(&Mode::SemanticOnly) && !metadata.legend.token_types.is_empty();
    let mut matched = 0;
    for sample in corpus::samples().filter(|s| s.language == language) {
        let source = INPUTS
            .iter()
            .find(|&&(l, s, _)| l == sample.language && s == sample.size)
            .map(|&(_, _, source)| source)
            .unwrap();
        sample.verify(source);
        matched += 1;

        let mut pipeline = Pipeline::<L>::new(source);
        // Criterion drops each result inside the timed loop, like wall_time.
        macro_rules! measure {
            ($operation:literal, $p:ident => $run:expr) => {
                let mut group =
                    c.benchmark_group(format!("{language}/{}/{}", sample.size, $operation));
                group.throughput(Throughput::Bytes(sample.bytes as u64));
                group.bench_function(BenchmarkId::from_parameter(ARCH), |b| {
                    b.iter(|| {
                        let $p = &mut pipeline;
                        $run
                    })
                });
                group.finish();
            };
        }
        measure!("collect/syntax_only/zed", p => p.collect(Mode::SyntaxOnly));
        measure!("collect/syntax_only/vscode", p => p.collect_vscode());
        if semantic {
            measure!("collect/combined/zed", p => p.collect(Mode::Combined));
            measure!("collect/semantic_only", p => p.collect(Mode::SemanticOnly));
        }
        measure!("compose/syntax_only/zed", p => p.compose());
        measure!("highlight/syntax_only/zed", p => p.highlight());
        measure!("e2e/syntax_only/zed", p => p.e2e());
        measure!("highlight_html/syntax_only/zed", p => p.highlight_html());
    }
    assert_eq!(
        matched, 3,
        "{language} needs a small, medium and large sample"
    );
}
