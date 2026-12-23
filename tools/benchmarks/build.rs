//! Embed the same checked-in inputs in every runner, including remote profilers.

use std::{env, fmt::Write, fs, path::PathBuf};

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=corpus.tsv");
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut code = String::from("[\n");
    for row in include_str!("corpus.tsv").lines().skip(1) {
        let fields = row.split('\t').collect::<Vec<_>>();
        let [language, size, path] = fields[..] else {
            panic!("invalid benchmark input {row}");
        };
        let input = root.join(path);
        println!("cargo::rerun-if-changed={}", input.display());
        writeln!(
            code,
            "Sample {{ language: {language:?}, size: {size:?}, source: include_str!({input:?}) }},"
        )
        .unwrap();
    }
    code.push_str("]\n");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("inputs.rs"), code).unwrap();
}
