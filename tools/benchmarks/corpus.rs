//! Shared by the explicit downloader, benchmarks and corpus checks.

#[path = "input_path.rs"]
pub(crate) mod input_path;

use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf};

#[derive(Debug, Clone, Copy)]
pub struct Sample {
    pub language: &'static str,
    pub size: &'static str,
    pub bytes: usize,
    sha256: &'static str,
    pub upstream: &'static str,
    pub revision: &'static str,
    pub path: &'static str,
}

pub fn samples() -> impl Iterator<Item = Sample> {
    include_str!("corpus.tsv").lines().skip(1).map(|line| {
        let mut fields = line.split('\t');
        let mut next = || fields.next().expect("missing corpus column");
        let sample = Sample {
            language: next(),
            size: next(),
            bytes: next().parse().unwrap(),
            sha256: next(),
            upstream: next(),
            revision: next(),
            path: next(),
        };
        assert!(fields.next().is_none(), "extra column in {line}");
        sample
    })
}

impl Sample {
    pub fn cache_path(self) -> PathBuf {
        input_path::resolve(self.language, self.path, self.sha256)
    }

    pub fn verify(self, source: &str) {
        assert_eq!(source.len(), self.bytes, "unexpected length for {self:?}");
        assert_eq!(
            Sha256::digest(source.as_bytes())
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>(),
            self.sha256,
            "unexpected content for {self:?}"
        );
    }

    pub fn read(self) -> String {
        let source = fs::read_to_string(self.cache_path()).unwrap_or_else(|err| {
            panic!(
                "cannot read {} {} at {}@{}/{} ({err}). Run cargo run -p lumink-benchmarks --example fetch_corpus first",
                self.language, self.size, self.upstream, self.revision, self.path
            )
        });
        self.verify(&source);
        source
    }
}
