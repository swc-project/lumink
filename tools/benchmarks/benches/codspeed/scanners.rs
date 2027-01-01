mod support;

use criterion::{Criterion, criterion_group, criterion_main};
use lumink_core::Language;

fn benches(c: &mut Criterion) {
    macro_rules! bench {
        ($($module:ident::$ty:ident,)+) => {
            $(
                support::bench::<lumink_scanners::$module::$ty>(
                    c, lumink_scanners::$module::$ty.metadata().language
                );
            )+
        };
    }
    lumink_test_support::scanners!(bench);
}

criterion_group!(name = group; config = support::config(); targets = benches);
criterion_main!(group);
