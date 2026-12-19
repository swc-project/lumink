//! CodSpeed wall time of the Markdown adapter on the corpus.

mod support;

use criterion::{Criterion, criterion_group, criterion_main};
use lumink_language_markdown::Markdown;

fn benches(c: &mut Criterion) {
    support::bench::<Markdown>(c, "markdown");
}

criterion_group!(name = group; config = support::config(); targets = benches);
criterion_main!(group);
