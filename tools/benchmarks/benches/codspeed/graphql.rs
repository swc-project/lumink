//! CodSpeed wall time of the Graphql adapter on the corpus.

mod support;

use criterion::{Criterion, criterion_group, criterion_main};
use lumink_language_graphql::Graphql;

fn benches(c: &mut Criterion) {
    support::bench::<Graphql>(c, "graphql");
}

criterion_group!(name = group; config = support::config(); targets = benches);
criterion_main!(group);
