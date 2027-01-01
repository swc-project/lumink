//! Warm wall time. Build without the profiler to measure on any host.

mod support;

use lumink_core::{Language, Mode};
use std::{
    fmt::Debug,
    hint::black_box,
    time::{Duration, Instant},
};
use support::{
    Pipeline,
    corpus::{Sample, samples},
};

fn median<T>(mut run: impl FnMut() -> T) -> f64 {
    // Include dropping each result so the loop has bounded memory use.
    let mut batch = |count: usize| {
        let start = Instant::now();
        for _ in 0..count {
            drop(black_box(run()));
        }
        start.elapsed()
    };
    // Warm even a slow operation before calibrating the timed batches.
    batch(1);
    let mut count = 1;
    while batch(count) < Duration::from_millis(3) {
        count *= 2;
    }
    let mut seconds: [f64; 9] = std::array::from_fn(|_| batch(count).as_secs_f64() / count as f64);
    seconds.sort_by(f64::total_cmp);
    seconds[seconds.len() / 2]
}

struct Report<'a> {
    filter: &'a str,
    list: bool,
    matched: usize,
}

impl Report<'_> {
    fn run<L: Language + Default>(&mut self, sample: Sample, semantic: bool)
    where
        L::Error: Debug,
    {
        let mut input = None;
        let mut measure = |operation: &str, time: fn(&mut Pipeline<L>) -> f64| {
            let name = format!("{}/{}/{operation}", sample.language, sample.size);
            if !name.contains(self.filter) {
                return;
            }
            self.matched += 1;
            if self.list {
                println!("{name}");
                return;
            }
            let pipeline = input.get_or_insert_with(|| Pipeline::new(sample.source));
            let seconds = time(pipeline);
            println!(
                "{name}\t{}\t{:.6}\t{:.3}",
                sample.source.len(),
                seconds * 1000.,
                sample.source.len() as f64 / seconds / 1e6
            );
        };
        measure("collect/syntax_only/zed", |p| {
            median(|| p.collect(Mode::SyntaxOnly))
        });
        measure("collect/syntax_only/vscode", |p| {
            median(|| p.collect_vscode())
        });
        if semantic {
            measure("collect/combined/zed", |p| {
                median(|| p.collect(Mode::Combined))
            });
            measure("collect/semantic_only", |p| {
                median(|| p.collect(Mode::SemanticOnly))
            });
        }
        measure("compose/syntax_only/zed", |p| median(|| p.compose()));
        measure("highlight/syntax_only/zed", |p| median(|| p.highlight()));
        measure("e2e/syntax_only/zed", |p| median(|| p.e2e()));
        measure("highlight_html/syntax_only/zed", |p| {
            median(|| p.highlight_html())
        });
    }
}

fn main() {
    let mut list = false;
    let mut filter = String::new();
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--bench" => (),
            "--list" | "--test" => list = true,
            _ if filter.is_empty() => filter = arg,
            _ => panic!("expected a single benchmark name filter"),
        }
    }
    let mut report = Report {
        filter: &filter,
        list,
        matched: 0,
    };
    if !list {
        println!("benchmark\tbytes\tms\tMB/s");
    }
    macro_rules! register {
        ($($(#[$attr:meta])* $id:ident: $adapter:ty, $profile:ident;)*) => {
            $(
                $(#[$attr])*
                {
                    let language = stringify!($id).replace('_', "-");
                    for sample in samples().filter(|s| s.language == language) {
                        report.run::<$adapter>(sample, stringify!($profile) == "semantic");
                    }
                }
            )*
        }
    }
    support::languages!(register);
    assert!(report.matched > 0, "no enabled benchmarks match {filter:?}");
}
