use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Debug,
    fs,
    path::Path,
};

use lumink_core::{
    InvalidOutput, Language, Mode, SyntaxMode, TokenizeError, TokenizedDocument, tokenize_semantic,
};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::{deviations::Registry, invariants, rendering, semantic, textmate, zed};

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Profile {
    extensions: Vec<String>,
    semantic: Option<String>,
    semantic_only: bool,
    #[serde(default)]
    semantic_unavailable: BTreeMap<String, String>,
}

fn profiles() -> BTreeMap<String, Profile> {
    serde_json::from_str(lumink_test_support::PROFILES).unwrap()
}

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn directories(dir: &Path) -> BTreeSet<String> {
    fs::read_dir(dir)
        .unwrap()
        .map(Result::unwrap)
        .filter(|entry| entry.file_type().unwrap().is_dir())
        .map(|entry| entry.file_name().into_string().unwrap())
        .collect()
}

pub fn verify_languages(names: &[&str], scanners: &[&str]) {
    let mut registered: BTreeSet<_> = names.iter().map(|s| s.to_string()).collect();
    assert_eq!(directories(&root().join("../languages")), registered);
    let manifest: toml::Table =
        toml::from_str(include_str!("../../crates/lumink/Cargo.toml")).unwrap();
    let features = manifest["features"].as_table().unwrap();
    let public: BTreeSet<_> = features
        .iter()
        .filter_map(|(name, deps)| {
            deps.as_array()
                .unwrap()
                .iter()
                .any(|dep| dep.as_str().unwrap().starts_with("lumink-scanners/"))
                .then_some(name.as_str())
        })
        .collect();
    assert_eq!(public, scanners.iter().copied().collect());
    assert_eq!(public.len(), scanners.len());
    let textmate: Value =
        serde_json::from_str(include_str!("../../tools/reference/pins/textmate.json")).unwrap();
    let scopes = textmate["scopes"].as_object().unwrap();
    assert_eq!(public, scopes.keys().map(String::as_str).collect());
    registered.extend(scanners.iter().map(|s| s.to_string()));
    assert_eq!(directories(&root().join("languages")), registered);
    assert_eq!(profiles().into_keys().collect::<BTreeSet<_>>(), registered);
}

pub fn files(root: &Path) -> BTreeSet<String> {
    let mut result = BTreeSet::new();
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).unwrap_or_else(|err| panic!("{}: {err}", dir.display())) {
            let entry = entry.unwrap();
            let kind = entry.file_type().unwrap();
            let path = entry.path();
            if kind.is_dir() {
                pending.push(path);
            } else {
                assert!(kind.is_file(), "expected regular file: {}", path.display());
                result.insert(
                    path.strip_prefix(root)
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .replace(std::path::MAIN_SEPARATOR, "/"),
                );
            }
        }
    }
    result
}

pub fn run(language: &str, check: fn(&mut Case<'_>)) {
    let directory = root().join("languages").join(language);
    let profile = profiles().remove(language).unwrap();
    let inputs = directory.join("inputs");
    let names = files(&inputs);
    assert!(!names.is_empty(), "no inputs for {language}");
    assert!(names.len() <= 100, "too many inputs for {language}");
    for (name, reason) in &profile.semantic_unavailable {
        assert!(
            profile.semantic.is_some() && names.contains(name) && !reason.trim().is_empty(),
            "invalid semantic exception: {name}"
        );
    }
    let references = directory.join("references");
    let mut unused = files(&references);
    if root().join("../parsers").join(language).is_dir() {
        let manifest = "parser/manifest.tsv";
        assert!(
            unused.remove(manifest),
            "missing {language} parser reference"
        );
        let table = fs::read_to_string(references.join(manifest)).unwrap();
        let registered = table
            .lines()
            .skip(1)
            .map(|row| row.split_once('\t').unwrap().0.to_owned())
            .collect::<BTreeSet<_>>();
        assert_eq!(registered, names, "{language} parser inputs");
    }
    let mut registry = Registry::load(&directory.join("deviations"));
    let mut digests = BTreeMap::new();
    for name in &names {
        eprintln!("checking {language}/{name}");
        let source = fs::read_to_string(inputs.join(name)).unwrap();
        assert!(!source.is_empty(), "empty input: {language}/{name}");
        let digest = Sha256::digest(source.as_bytes());
        if let Some(other) = digests.insert(digest, name) {
            panic!("duplicate {language} inputs: {other} and {name}");
        }
        let digest = digest.iter().map(|b| format!("{b:02x}")).collect();
        let mut case = Case {
            name,
            source: &source,
            digest,
            profile: &profile,
            references: &references,
            unused: &mut unused,
            registry: &mut registry,
        };
        assert!(
            profile.extensions.iter().any(|ext| ext == case.extension()),
            "unknown input {name}"
        );
        check(&mut case);
    }
    assert!(unused.is_empty(), "unmatched references: {unused:?}");
    registry.finish(language);
}

pub struct Case<'a> {
    name: &'a str,
    source: &'a str,
    digest: String,
    profile: &'a Profile,
    references: &'a Path,
    unused: &'a mut BTreeSet<String>,
    registry: &'a mut Registry,
}

impl<'a> Case<'a> {
    pub fn name(&self) -> &str {
        self.name
    }

    pub fn filename(&self) -> &str {
        self.name.rsplit('/').next().unwrap()
    }

    pub fn extension(&self) -> &str {
        self.filename()
            .rsplit_once('.')
            .expect("input needs extension")
            .1
    }

    fn read(&mut self, channel: &str, extension: &str) -> String {
        let name = format!("{channel}/{}.{extension}", self.name);
        assert!(
            self.unused.remove(&name),
            "missing or reused reference: {name}"
        );
        fs::read_to_string(self.references.join(name)).unwrap()
    }

    fn syntax(&mut self, projection: invariants::Projection<'_>) {
        let syntax = projection.plain.syntax_mode().unwrap();
        let channel = match syntax {
            SyntaxMode::Zed => "zed",
            SyntaxMode::Vscode => "textmate",
        };
        let data = self.read(channel, "tsv");
        let (header, rows) = data.split_once('\n').expect("missing reference header");
        let header: Value = serde_json::from_str(header.strip_prefix("# ").unwrap()).unwrap();
        assert_eq!(
            header["source"]["sha256"], self.digest,
            "stale {channel} reference"
        );
        assert_eq!(header["source"]["byteLength"], self.source.len());
        let compare = |document: &TokenizedDocument<'_>| match syntax {
            SyntaxMode::Zed => zed::compare(document, rows),
            SyntaxMode::Vscode => {
                textmate::compare(document, rows, header["rootScope"].as_str().unwrap())
            }
        };
        // Some adapters refine their syntax captures when binding information is available.
        let plain = compare(&projection.plain);
        let enriched = compare(&projection.combined);
        let mut changes = plain
            .intersection(&enriched)
            .cloned()
            .collect::<BTreeSet<_>>();
        changes.extend(
            plain
                .difference(&enriched)
                .map(|row| format!("syntax {row}")),
        );
        changes.extend(
            enriched
                .difference(&plain)
                .map(|row| format!("combined {row}")),
        );
        self.registry.check(channel, self.name, changes);
    }

    pub fn check<L: Language>(&mut self, mut language: L)
    where
        L::Error: Debug,
    {
        let export = tokenize_semantic(&mut language, self.source).unwrap();
        for projection in self.behavior(&mut language, Some(&export)) {
            self.syntax(projection);
        }
        if self.profile.semantic_unavailable.contains_key(self.name) {
            return;
        }
        if let Some(producer) = self.profile.semantic.as_deref() {
            let data = self.read("semantic", "json");
            let changes = semantic::compare(&export, &self.digest, producer, &data);
            self.registry.check("semantic", self.name, changes);
        } else {
            assert!(
                export.semantic_tokens().is_empty(),
                "missing semantic reference profile"
            );
        }
    }

    pub fn check_scanner(&mut self, mut language: impl Language<Error = InvalidOutput>) {
        invariants::scanner_edits(&mut language, self.source);
        self.check_without_export(language, InvalidOutput::UnsupportedMode(Mode::SemanticOnly));
    }

    pub fn check_without_export<L: Language>(&mut self, mut language: L, expected: L::Error)
    where
        L::Error: Debug + PartialEq,
    {
        assert!(self.profile.semantic.is_none());
        assert!(matches!(
            tokenize_semantic(&mut language, self.source),
            Err(TokenizeError::Language(error)) if error == expected
        ));
        for projection in self.behavior(&mut language, None) {
            self.syntax(projection);
        }
    }

    pub fn check_behavior<L: Language>(&self, mut language: L)
    where
        L::Error: Debug,
    {
        let export = tokenize_semantic(&mut language, self.source).unwrap();
        self.behavior(&mut language, Some(&export));
    }

    fn behavior<L: Language>(
        &self,
        language: &mut L,
        export: Option<&TokenizedDocument<'_>>,
    ) -> [invariants::Projection<'a>; 2]
    where
        L::Error: Debug,
    {
        let documents =
            invariants::check(language, self.source, export, self.profile.semantic_only);
        rendering::check(language, self.source);
        invariants::recovery(language, self.source);
        documents
    }
}
