#[path = "../benches/support/catalog.rs"]
mod catalog;
#[path = "../corpus.rs"]
mod corpus;

use corpus::samples;
use std::collections::BTreeSet;

#[test]
fn catalog_covers_all_languages_and_required_sizes() {
    let mut languages = BTreeSet::new();
    macro_rules! register {
        ($($(#[$attr:meta])* $id:ident: $adapter:ty, $profile:ident;)*) => {
            $(
                assert!(languages.insert(stringify!($id).replace('_', "-")));
            )*
        };
    }
    catalog::languages!(register);
    let mut scanners = BTreeSet::new();
    macro_rules! scanner_ids {
        ($($module:ident::$ty:ident,)+) => {
            $(scanners.insert(stringify!($module).replace('_', "-"));)+
        };
    }
    lumink_test_support::scanners!(scanner_ids);
    let mut keys = BTreeSet::new();
    for sample in samples() {
        assert!(languages.contains(sample.language));
        assert!(keys.insert((sample.language, sample.size)));
        let kib = 1024;
        let range = match sample.size {
            "snippet" if scanners.contains(sample.language) => 1..kib,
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
    for language in &languages {
        let required: &[&str] = if scanners.contains(language) {
            &["snippet"]
        } else {
            &["small", "medium", "large"]
        };
        for size in required {
            assert!(
                keys.contains(&(language.as_str(), *size)),
                "missing {language}/{size}"
            );
        }
    }
}

#[test]
fn samples_belong_to_their_correctness_suite() {
    let profiles: serde_json::Value = serde_json::from_str(lumink_test_support::PROFILES).unwrap();
    let mut sources = BTreeSet::new();
    for (row, sample) in include_str!("../corpus.tsv").lines().skip(1).zip(samples()) {
        let path = row.rsplit_once('\t').unwrap().1;
        let (suite, variant) = match sample.language {
            "javascript" => ("typescript", Some("js")),
            "typescript" => ("typescript", Some("ts")),
            "tsx" | "jsx" => ("typescript", Some(sample.language)),
            "json" | "jsonc" => ("json", Some(sample.language)),
            name => (name, None),
        };
        let extension = path.rsplit_once('.').unwrap().1;
        let extensions = profiles[suite]["extensions"].as_array().unwrap();
        assert!(extensions.iter().any(|ext| ext == extension), "{path}");
        if let Some(variant) = variant {
            assert_eq!(variant, extension, "{path}");
        }
        assert!(sources.insert(sample.source), "duplicate input {path}");
        assert!(
            std::path::Path::new(path)
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
        );
        assert!(
            path.starts_with(&format!("tests/languages/{suite}/inputs/")),
            "{path}"
        );
    }
}
