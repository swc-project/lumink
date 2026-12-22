//! CodSpeed wall time of the Dart adapter on the corpus.

mod support;

use criterion::{Criterion, criterion_group, criterion_main};
use lumink_language_dart::Dart;

fn benches(c: &mut Criterion) {
    support::bench::<Dart>(c, "dart");
}

criterion_group!(name = group; config = support::config(); targets = benches);
criterion_main!(group);
