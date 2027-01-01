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
    fn run<L: Language + Default>(&mut self, sample: Sample<'_>, semantic: bool)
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

// Local experiments are prepared once, before timing. They never enter the
// paired inventory, which requires identical checked-in bytes on both sides.
struct Input {
    language: String,
    size: &'static str,
    source: String,
}

impl Input {
    fn stress(language: String) -> Self {
        let seed = samples()
            .filter(|s| s.language == language)
            .min_by_key(|s| s.source.len())
            .unwrap_or_else(|| panic!("no seed for {language}"));
        let line = format!("{}\n", seed.source);
        Self {
            language,
            size: "stress",
            source: line.repeat((1024_usize * 1024).div_ceil(line.len())),
        }
    }

    fn sample(&self) -> Sample<'_> {
        Sample {
            language: &self.language,
            size: self.size,
            source: &self.source,
        }
    }
}

fn main() {
    let mut list = false;
    let mut filter = String::new();
    let mut input = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--bench" => (),
            "--list" | "--test" => list = true,
            "--input" if input.is_none() => {
                let language = args.next().expect("--input requires a language and a file");
                let file = args.next().expect("--input requires a file");
                // Cargo runs benches in the package directory. Resolve paths
                // from the same workspace root as the committed corpus.
                let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../..")
                    .join(&file);
                input = Some(Input {
                    language,
                    size: "local",
                    source: std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{file}: {e}")),
                });
            }
            "--stress" if input.is_none() => {
                input = Some(Input::stress(
                    args.next().expect("--stress requires a language"),
                ));
            }
            _ if filter.is_empty() && !arg.starts_with("--") => filter = arg,
            _ => panic!("expected [--list] [--input LANGUAGE FILE | --stress LANGUAGE] [FILTER]"),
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
    let selected = match &input {
        Some(input) => vec![input.sample()],
        None => samples().collect(),
    };
    macro_rules! register {
        ($($(#[$attr:meta])* $id:ident: $adapter:ty, $profile:ident;)*) => {
            $(
                $(#[$attr])*
                {
                    let language = stringify!($id).replace('_', "-");
                    for sample in selected.iter().copied().filter(|s| s.language == language) {
                        report.run::<$adapter>(sample, stringify!($profile) == "semantic");
                    }
                }
            )*
        }
    }
    support::languages!(register);
    assert!(report.matched > 0, "no enabled benchmarks match {filter:?}");
}
