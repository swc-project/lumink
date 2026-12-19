//! CodSpeed wall time of the Toml adapter on the corpus.

mod support;

use criterion::{Criterion, criterion_group, criterion_main};
use lumink_language_toml::Toml;

fn benches(c: &mut Criterion) {
    support::bench::<Toml>(c, "toml");
}

criterion_group!(name = group; config = support::config(); targets = benches);
criterion_main!(group);
