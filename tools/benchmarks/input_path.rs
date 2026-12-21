//! Use the same input for local benchmarks, the downloader and CodSpeed.

use std::path::{Path, PathBuf};

pub fn resolve(language: &str, upstream_path: &str, sha256: &str) -> PathBuf {
    assert!(sha256.len() == 64 && sha256.bytes().all(|byte| byte.is_ascii_hexdigit()));
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    if language == "go" {
        let source = root
            .join("../../parsers/go/tests/fixtures/go")
            .join(upstream_path);
        // Never let the downloader write to a tracked parser fixture.
        assert!(source.is_file(), "missing Go fixture {}", source.display());
        return source;
    }
    let fixture = root
        .join("fixtures")
        .join(language)
        .join(upstream_path.rsplit('/').next().unwrap());
    if fixture.is_file() {
        return fixture;
    }
    root.join("../../target/benchmark-inputs").join(sha256)
}
