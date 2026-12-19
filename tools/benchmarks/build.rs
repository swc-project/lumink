//! Embed the corpus in the CodSpeed benchmarks.
//!
//! CI builds these benchmarks on one machine and runs them on another, so they
//! cannot read the input cache at run time. Other targets read the cache and
//! build without it.

use std::{env, fmt::Write, fs, path::PathBuf};

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=corpus.tsv");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("inputs.rs");
    if env::var_os("CARGO_FEATURE_CODSPEED").is_none() {
        return;
    }

    // Keep the lookup in sync with `Sample::cache_path` in corpus.rs.
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let manifest = fs::read_to_string(root.join("corpus.tsv")).unwrap();
    let mut code = String::from("pub static INPUTS: &[(&str, &str, &str)] = &[\n");
    for line in manifest.lines().skip(1) {
        let fields: Vec<_> = line.split('\t').collect();
        let [language, size, _, sha256, _, _, path] = fields[..] else {
            panic!("unexpected corpus line {line}");
        };
        let fixture = root
            .join("fixtures")
            .join(language)
            .join(path.rsplit('/').next().unwrap());
        let input = if fixture.is_file() {
            fixture
        } else {
            root.join("../../target/benchmark-inputs").join(sha256)
        };
        assert!(
            input.is_file(),
            "missing {language} {size} input at {}. Run cargo run -p lumink-benchmarks --example fetch_corpus first",
            input.display()
        );
        println!("cargo::rerun-if-changed={}", input.display());
        writeln!(
            code,
            "    ({language:?}, {size:?}, include_str!({input:?})),"
        )
        .unwrap();
    }
    code.push_str("];\n");
    fs::write(out, code).unwrap();
}
