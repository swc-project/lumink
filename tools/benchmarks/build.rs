//! Embed the same checked-in inputs in every runner, including remote profilers.

use std::{collections::BTreeMap, env, fmt::Write, fs, path::PathBuf};

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=corpus.tsv");
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut code = String::from("[\n");
    let mut sizes = BTreeMap::<_, Vec<_>>::new();
    for row in include_str!("corpus.tsv").lines().skip(1) {
        let fields = row.split('\t').collect::<Vec<_>>();
        let [language, size, path] = fields[..] else {
            panic!("invalid benchmark input {row}");
        };
        let input = root.join(path);
        sizes
            .entry(language.replace('-', "_"))
            .or_default()
            .push(size);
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

    // Gungraun needs a static attribute for each size present in the corpus.
    let mut cases = String::from("macro_rules! cases {\n");
    for (id, sizes) in sizes {
        writeln!(cases, "({id}, $item:item) => {{ #[library_benchmark]").unwrap();
        for size in sizes {
            writeln!(cases, "#[bench::{size}(input({size:?}))]").unwrap();
        }
        cases.push_str("$item };\n");
    }
    cases.push_str("}\n");
    fs::write(out.join("cases.rs"), cases).unwrap();
}
