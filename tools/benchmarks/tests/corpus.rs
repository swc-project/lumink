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
        let kib = 1024;
        let range = match sample.size {
            "small" => kib..4 * kib,
            "medium" => 6 * kib..18 * kib,
            "large" => 20 * kib..100 * kib,
            _ => panic!("unknown size"),
        };
        assert!(
            range.contains(&sample.source.len()),
            "{} {}",
            sample.language,
            sample.size
        );
    }
    assert_eq!(keys.len(), languages.len() * 3);
}

#[test]
fn samples_belong_to_their_correctness_suite() {
    let mut sources = BTreeSet::new();
    for (row, sample) in include_str!("../corpus.tsv").lines().skip(1).zip(samples()) {
        let path = row.rsplit_once('\t').unwrap().1;
        let (suite, extension) = match sample.language {
            "javascript" => ("typescript", "js"),
            "typescript" => ("typescript", "ts"),
            "tsx" | "jsx" => ("typescript", sample.language),
            "jsonc" => ("json", "jsonc"),
            "markdown" => ("markdown", "md"),
            "python" => ("python", "py"),
            "rust" => ("rust", "rs"),
            "yaml" if path.ends_with(".yml") => ("yaml", "yml"),
            name => (name, name),
        };
        assert!(sources.insert(sample.source), "duplicate input {path}");
        assert!(path.ends_with(&format!(".{extension}")), "{path}");
        assert!(
            std::path::Path::new(path)
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
        );
        assert!(
            path.starts_with(&format!("tests/languages/{suite}/inputs/"))
                || path.starts_with(&format!("parsers/{suite}/tests/fixtures/{suite}/")),
            "{path}"
        );
    }
}
