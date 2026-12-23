#[path = "../benches/support/catalog.rs"]
mod catalog;
#[path = "../corpus.rs"]
mod corpus;

use corpus::samples;
use std::collections::BTreeSet;

#[test]
fn catalog_covers_three_sizes_each() {
    let mut languages = BTreeSet::new();
    macro_rules! register {
        ($($(#[$attr:meta])* $id:ident: $adapter:ty, $profile:ident;)*) => {
            $(
                assert!(languages.insert(stringify!($id)));
            )*
        };
    }
    catalog::languages!(register);
    let mut keys = BTreeSet::new();
    for sample in samples() {
        assert!(languages.contains(sample.language));
        assert!(keys.insert((sample.language, sample.size)));
        assert!(
            sample.revision.len() == 40 && sample.revision.bytes().all(|b| b.is_ascii_hexdigit())
        );
        let kib = 1024;
        let range = match sample.size {
            "small" => kib..4 * kib,
            "medium" => 6 * kib..18 * kib,
            "large" => 20 * kib..100 * kib,
            _ => panic!("unknown size"),
        };
        assert!(range.contains(&sample.bytes), "{sample:?}");
    }
    assert_eq!(keys.len(), languages.len() * 3);
}

#[test]
fn checked_in_samples_match_the_manifest() {
    for sample in samples().filter(|s| corpus::input_path::checked_in(s.language, s.path).is_some())
    {
        sample.read();
    }
}
