//! CodSpeed wall time of the Go adapter on the corpus.

mod support;

use criterion::{Criterion, criterion_group, criterion_main};
use lumink_language_go::Go;

fn benches(c: &mut Criterion) {
    support::bench::<Go>(c, "go");
}

criterion_group!(name = group; config = support::config(); targets = benches);
criterion_main!(group);
