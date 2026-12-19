//! CodSpeed wall time of the Python adapter on the corpus.

mod support;

use criterion::{Criterion, criterion_group, criterion_main};
use lumink_language_python::Python;

fn benches(c: &mut Criterion) {
    support::bench::<Python>(c, "python");
}

criterion_group!(name = group; config = support::config(); targets = benches);
criterion_main!(group);
