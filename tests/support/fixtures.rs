//! Pair each original input with output from an independent producer.
use std::{
    fmt::Write,
    fs,
    ops::Range,
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};

pub struct Input {
    pub name: String,
    pub source: String,
    pub tests: PathBuf,
}

impl Input {
    pub fn snapshot(&self, producer: &str, extension: &str) -> PathBuf {
        self.tests
            .join("snapshots")
            .join(producer)
            .join(format!("{}.{extension}", self.name))
    }

    pub fn read(&self, producer: &str, extension: &str) -> String {
        let path = self.snapshot(producer, extension);
        fs::read_to_string(&path).unwrap_or_else(|err| {
            panic!(
                "{}: {err}. Regenerate {producer} snapshots.",
                path.display()
            )
        })
    }
}

pub fn inputs(manifest: &str, group: &str, extensions: &[&str]) -> Vec<Input> {
    let tests = Path::new(manifest).join("tests");
    let root = tests.join("inputs");
    let directory = root.join(group);
    let mut result = Vec::new();
    for entry in
        fs::read_dir(&directory).unwrap_or_else(|err| panic!("{}: {err}", directory.display()))
    {
        let path = entry.unwrap().path();
        if !path.is_file()
            || !path
                .extension()
                .and_then(|v| v.to_str())
                .is_some_and(|v| extensions.contains(&v))
        {
            continue;
        }
        result.push(Input {
            name: path
                .strip_prefix(&root)
                .unwrap()
                .to_str()
                .unwrap()
                .replace(std::path::MAIN_SEPARATOR, "/"),
            source: fs::read_to_string(&path).unwrap(),
            tests: tests.clone(),
        });
    }
    result.sort_by(|a, b| a.name.cmp(&b.name));
    assert!(
        !result.is_empty(),
        "no test inputs in {}",
        directory.display()
    );
    result
}

pub fn sha256(source: &str) -> String {
    let mut text = String::with_capacity(64);
    for byte in Sha256::digest(source.as_bytes()) {
        write!(text, "{byte:02x}").unwrap();
    }
    text
}

/// Record each highlight's UTF-8 byte range, diagnostic role and escaped source text.
pub fn highlight_snapshot<'a>(
    source: &str,
    highlights: impl IntoIterator<Item = (Range<usize>, &'a str)>,
) -> String {
    let mut output = String::new();
    for (range, role) in highlights {
        let (start, end) = (range.start, range.end);
        writeln!(output, "{start}..{end} {role} {:?}", &source[range]).unwrap();
    }
    output
}

pub fn snapshot_settings(manifest: &str) -> insta::Settings {
    let mut settings = insta::Settings::clone_current();
    settings.set_snapshot_path(Path::new(manifest).join("tests/snapshots/lumink"));
    settings.set_prepend_module_to_snapshot(false);
    settings.set_omit_expression(true);
    settings
}

/// Store file-backed comparisons next to the upstream snapshots for this adapter.
#[macro_export]
macro_rules! assert_snapshot {
    ($($args:tt)*) => {
        $crate::fixtures::snapshot_settings(env!("CARGO_MANIFEST_DIR")).bind(|| insta::assert_snapshot!($($args)*))
    };
}

/// An absent report means that every compared range agrees.
pub fn assert_report(manifest: impl AsRef<Path>, name: &str, actual: &str) {
    let path = manifest.as_ref().join("tests/snapshots/lumink").join(name);
    if std::env::var("INSTA_UPDATE").as_deref() == Ok("always") {
        if actual.is_empty() {
            if path.exists() {
                fs::remove_file(&path).unwrap();
            }
        } else {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, actual).unwrap();
        }
    }
    let expected = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => panic!("{}: {error}", path.display()),
    };
    assert_eq!(actual, expected, "{}", path.display());
}
