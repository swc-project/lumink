//! Use the same input for local benchmarks, the downloader and CodSpeed.

use std::path::{Path, PathBuf};

pub fn resolve(language: &str, upstream_path: &str, sha256: &str) -> PathBuf {
    assert!(sha256.len() == 64 && sha256.bytes().all(|byte| byte.is_ascii_hexdigit()));
    checked_in(language, upstream_path).unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/benchmark-inputs")
            .join(sha256)
    })
}

pub fn checked_in(language: &str, upstream_path: &str) -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    if matches!(language, "dart" | "go") {
        let source = root
            .join("../../parsers")
            .join(language)
            .join("tests/fixtures")
            .join(language)
            .join(upstream_path);
        // Never let the downloader write to a tracked parser fixture.
        assert!(
            source.is_file(),
            "missing {language} fixture {}",
            source.display()
        );
        return Some(source);
    }
    let fixture = root
        .join("fixtures")
        .join(language)
        .join(upstream_path.rsplit('/').next().unwrap());
    fixture.is_file().then_some(fixture)
}
