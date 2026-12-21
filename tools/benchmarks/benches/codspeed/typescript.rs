//! CodSpeed wall time of the TypeScript-family adapters on the corpus.

mod support;

use criterion::{Criterion, criterion_group, criterion_main};
use lumink_language_json::{Json, Jsonc};
use lumink_language_typescript::{JavaScript, Jsx, Tsx, TypeScript};

fn benches(c: &mut Criterion) {
    support::bench::<TypeScript>(c, "typescript");
    support::bench::<Tsx>(c, "tsx");
    support::bench::<JavaScript>(c, "javascript");
    support::bench::<Jsx>(c, "jsx");
    support::bench::<Json>(c, "json");
    support::bench::<Jsonc>(c, "jsonc");
}

criterion_group!(name = group; config = support::config(); targets = benches);
criterion_main!(group);
