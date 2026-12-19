//! CodSpeed wall time of the Yaml adapter on the corpus.

mod support;

use criterion::{Criterion, criterion_group, criterion_main};
use lumink_language_yaml::Yaml;

fn benches(c: &mut Criterion) {
    support::bench::<Yaml>(c, "yaml");
}

criterion_group!(name = group; config = support::config(); targets = benches);
criterion_main!(group);
