//! Each entry accounts for an exact change in one upstream stream.
//! The ordinal is in the original stream for removals and in Lumink's for additions.
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

use serde::{Deserialize, Serialize};
use similar::{Algorithm, DiffTag, capture_diff_slices};

use crate::suite::files;

/// The kind determines what the reason must explain. All kinds require an
/// exact match, including differences still under review.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Kind {
    /// Which upstream behavior causes a problem and how it affects highlighting.
    UpstreamIssue,
    /// How Lumink's behavior benefits users.
    Improvement,
    /// Why the cost of matching upstream outweighs the benefit.
    Limitation,
    /// What remains to investigate or fix.
    Pending,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Registration {
    kind: Kind,
    reason: String,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    input: String,
    changes: Vec<String>,
}

pub type Changes = BTreeSet<String>;

pub fn compare(upstream: &[String], lumink: &[String]) -> Changes {
    let mut changes = Changes::new();
    for op in capture_diff_slices(Algorithm::Myers, upstream, lumink) {
        if op.tag() == DiffTag::Equal {
            continue;
        }
        for i in op.old_range() {
            changes.insert(format!("-{i} {}", upstream[i]));
        }
        for i in op.new_range() {
            changes.insert(format!("+{i} {}", lumink[i]));
        }
    }
    changes
}

#[derive(Default)]
pub struct Registry {
    entries: BTreeMap<(String, String), Changes>,
    channels: BTreeMap<String, Summary>,
    errors: Vec<String>,
}

#[derive(Default, Serialize)]
struct Summary {
    checked: usize,
    exact: usize,
    registered: BTreeMap<Kind, usize>,
    unregistered: usize,
    obsolete: usize,
}

impl Registry {
    pub fn load(root: &Path) -> Self {
        let mut registry = Self::default();
        if !root.exists() {
            return registry;
        }
        for path in files(root) {
            let (channel, file) = path
                .split_once('/')
                .expect("expected deviations/CHANNEL/NAME.toml");
            assert!(file.ends_with(".toml") && !file.contains('/'), "{path}");
            let text = fs::read_to_string(root.join(&path)).unwrap();
            let registration = toml::from_str(&text).unwrap_or_else(|err| panic!("{path}: {err}"));
            registry.register(channel, registration, &path);
        }
        registry
    }

    fn register(&mut self, channel: &str, registration: Registration, path: &str) {
        let Registration {
            kind,
            reason,
            cases,
        } = registration;
        assert!(
            !reason.trim().is_empty() && !cases.is_empty(),
            "empty {kind:?} registration: {path}"
        );
        for case in cases {
            assert!(!case.changes.is_empty(), "no differences in {path}");
            let summary = self.channels.entry(channel.into()).or_default();
            *summary.registered.entry(kind).or_default() += case.changes.len();
            let expected = self
                .entries
                .entry((channel.into(), case.input))
                .or_default();
            for change in case.changes {
                assert!(
                    !change.is_empty() && expected.insert(change.clone()),
                    "invalid or duplicate entry in {path}: {change}"
                );
            }
        }
    }

    pub fn check(&mut self, channel: &str, input: &str, actual: Changes) {
        let summary = self.channels.entry(channel.into()).or_default();
        summary.checked += 1;
        summary.exact += usize::from(actual.is_empty());
        let expected = self
            .entries
            .remove(&(channel.into(), input.into()))
            .unwrap_or_default();
        if actual != expected {
            for change in actual.difference(&expected) {
                summary.unregistered += 1;
                self.errors
                    .push(format!("unregistered {channel} {input} {change}"));
            }
            for change in expected.difference(&actual) {
                summary.obsolete += 1;
                self.errors
                    .push(format!("obsolete {channel} {input} {change}"));
            }
        }
    }

    pub fn finish(mut self, language: &str) {
        if let Some(dir) = std::env::var_os("LUMINK_CONFORMANCE_DIR") {
            for ((channel, _), changes) in &self.entries {
                self.channels.entry(channel.clone()).or_default().obsolete += changes.len();
            }
            let path = Path::new(&dir).join(format!("{language}.json"));
            fs::write(path, serde_json::to_vec(&self.channels).unwrap()).unwrap();
        }
        assert!(
            self.entries.is_empty(),
            "unmatched registrations: {:?}",
            self.entries.keys()
        );
        assert!(self.errors.is_empty(), "\n{}", self.errors.join("\n"));
    }
}

#[test]
fn ties_and_duplicates_are_observable() {
    let a = String::from("0..1 string");
    let b = String::from("0..1 key");
    let expected = [a.clone(), b.clone()];
    assert!(!compare(&expected, &[b, a.clone()]).is_empty());
    assert_eq!(
        compare(&[a.clone(), a.clone()], &[a]),
        Changes::from(["-1 0..1 string".into()])
    );
}

#[test]
fn changes_must_match_in_both_directions() {
    for changes in [
        vec![],
        vec!["other"],
        vec!["reviewed", "other"],
        vec!["reviewed"],
    ] {
        let mut registry = Registry::default();
        registry.register(
            "zed",
            Registration {
                kind: Kind::Improvement,
                reason: "A local binding shadows the builtin.".into(),
                cases: vec![Case {
                    input: "sample.go".into(),
                    changes: vec!["reviewed".into()],
                }],
            },
            "shadowing.toml",
        );
        registry.check(
            "zed",
            "sample.go",
            changes.iter().map(|s| s.to_string()).collect(),
        );
        assert_eq!(registry.errors.is_empty(), changes == ["reviewed"]);
        assert!(registry.entries.is_empty());
    }
}

const PENDING: &str = r#"
kind = "pending"
reason = "Check why the class name loses its type capture."

[[cases]]
input = "sample.ts"
changes = ["-0 6..9 type"]
"#;

#[test]
fn pending_changes_still_require_an_exact_match() {
    let mut registry = Registry::default();
    registry.register("zed", toml::from_str(PENDING).unwrap(), "class.toml");
    registry.check(
        "zed",
        "sample.ts",
        Changes::from(["-0 6..9 variable".into()]),
    );
    let summary = &registry.channels["zed"];
    assert_eq!(summary.registered[&Kind::Pending], 1);
    assert_eq!((summary.checked, summary.exact), (1, 0));
    assert_eq!((summary.unregistered, summary.obsolete), (1, 1));
    assert_eq!(
        registry.errors,
        [
            "unregistered zed sample.ts -0 6..9 variable",
            "obsolete zed sample.ts -0 6..9 type",
        ]
    );
}

#[test]
#[should_panic(expected = "empty Pending registration")]
fn pending_changes_require_a_reason() {
    let mut registration: Registration = toml::from_str(PENDING).unwrap();
    registration.reason = "  ".into();
    Registry::default().register("zed", registration, "class.toml");
}
