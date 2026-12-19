//! CodSpeed wall time of the Lua adapter on the corpus.

mod support;

use criterion::{Criterion, criterion_group, criterion_main};
use lumink_language_lua::Lua;

fn benches(c: &mut Criterion) {
    support::bench::<Lua>(c, "lua");
}

criterion_group!(name = group; config = support::config(); targets = benches);
criterion_main!(group);
