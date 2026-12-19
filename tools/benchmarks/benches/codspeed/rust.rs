//! CodSpeed wall time of the Rust adapter on the corpus.

mod support;

use criterion::{Criterion, criterion_group, criterion_main};
use lumink_language_rust::Rust;

fn benches(c: &mut Criterion) {
    support::bench::<Rust>(c, "rust");
}

criterion_group!(name = group; config = support::config(); targets = benches);
criterion_main!(group);
