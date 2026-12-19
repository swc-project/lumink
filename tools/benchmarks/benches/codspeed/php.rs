//! CodSpeed wall time of the Php adapter on the corpus.

mod support;

use criterion::{Criterion, criterion_group, criterion_main};
use lumink_language_php::Php;

fn benches(c: &mut Criterion) {
    support::bench::<Php>(c, "php");
}

criterion_group!(name = group; config = support::config(); targets = benches);
criterion_main!(group);
