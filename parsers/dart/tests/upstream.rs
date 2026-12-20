//! Offline scanner and listener checks. Only the reference generator needs Dart.

use std::{collections::BTreeSet, fmt::Write, fs, path::Path};

use lumink_parser_dart::{Binding, EventKind as E, Group, Role, parse, span_text};
use sha2::{Digest, Sha256};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/dart");
const MANIFEST: &str = include_str!("fixtures/dart/manifest.tsv");

fn digest(source: &str) -> String {
    let mut hex = String::with_capacity(64);
    for byte in Sha256::digest(source.as_bytes()) {
        write!(hex, "{byte:02x}").unwrap();
    }
    hex
}

fn fixtures(suite: &str, mut check: impl FnMut(&str, &str, [&str; 3])) -> usize {
    let mut paths = BTreeSet::new();
    let mut sources = BTreeSet::new();
    let mut count = 0;
    for row in MANIFEST.lines().skip(1) {
        let fields = row.split('\t').collect::<Vec<_>>();
        let [path, group, hash, tokens, names, structure] = fields[..] else {
            panic!("invalid fixture row {row}");
        };
        assert!(paths.insert(path), "duplicate path {path}");
        assert!(sources.insert(hash), "duplicate input {path}");
        if group == suite {
            let source = fs::read_to_string(Path::new(ROOT).join(path)).unwrap();
            assert_eq!(digest(&source), hash, "{path} source");
            check(path, &source, [tokens, names, structure]);
            count += 1;
        }
    }
    assert_eq!(paths.len(), 100);
    count
}

fn checked_events(path: &str, source: &str, mut check: impl FnMut(E, u32, u32)) {
    let mut stack = Vec::new();
    let mut end = 0;
    parse(source, |event| {
        let span = event.span;
        assert!(span.start >= end, "{path} {event:?}");
        let gap = span_text(source, end..span.start);
        assert!(gap.trim().is_empty(), "{path} missing {gap:?}");
        let text = span_text(source, span);
        match event.kind {
            E::Begin(group) => stack.push(group),
            E::End(group) => assert_eq!(stack.pop(), Some(group), "{path}"),
            E::Error => (),
            _ => assert!(!text.is_empty(), "{path} {event:?}"),
        }
        end = span.end;
        check(event.kind, span.start, end);
    });
    assert!(stack.is_empty(), "{path}");
    assert!(source[end as usize..].trim().is_empty(), "{path}");
}

#[test]
fn valid_units_match_sdk_tokens_declarations_and_structure() {
    let count = fixtures("valid", |path, source, hashes| {
        let mut tokens = String::new();
        let mut names = String::new();
        let mut structure = String::new();
        let mut string_start = None;
        let mut last_end = 0;
        checked_events(path, source, |kind, start, end| {
            match kind {
                E::Name(Role::Declaration(_)) => writeln!(names, "{start} {end}").unwrap(),
                E::Begin(Group::TypeArguments | Group::TypeParameters) => {
                    let tag = if kind == E::Begin(Group::TypeArguments) {
                        'A'
                    } else {
                        'T'
                    };
                    writeln!(structure, "{start} {} {tag}", start + 1).unwrap();
                }
                E::Interpolation if span_text(source, start..end).starts_with('$') => {
                    writeln!(structure, "{start} {end} I").unwrap();
                }
                E::Error => panic!("{path} unexpected recovery at {start}"),
                _ => (),
            }
            if start == end {
                return;
            }
            // Escapes have a separate capture in Lumink. The SDK returns
            // whole literal segments, stopping at interpolation boundaries.
            let string = matches!(kind, E::String | E::Escape);
            if (!string || start != last_end)
                && let Some(left) = string_start.take()
            {
                writeln!(tokens, "{left} {last_end} string").unwrap();
            }
            last_end = end;
            let class = match kind {
                E::Name(Role::Declaration(Binding::Operator)) => "symbol",
                E::Name(_) | E::Keyword | E::Boolean | E::Null => "word",
                E::Comment { .. } => "comment",
                E::Number => "number",
                E::String | E::Escape => {
                    string_start.get_or_insert(start);
                    return;
                }
                _ => "symbol",
            };
            writeln!(tokens, "{start} {end} {class}").unwrap();
        });
        if let Some(left) = string_start {
            writeln!(tokens, "{left} {last_end} string").unwrap();
        }
        assert_eq!(digest(&tokens), hashes[0], "{path} physical tokens");
        assert_eq!(digest(&names), hashes[1], "{path} declarations");
        assert_eq!(
            digest(&structure),
            hashes[2],
            "{path} generics and interpolation"
        );
    });
    assert_eq!(count, 85);
}

#[test]
fn malformed_units_keep_the_next_function_and_parameter() {
    let count = fixtures("recovery", |path, source, hashes| {
        assert_eq!(hashes, ["-"; 3], "{path}");
        checked_events(path, source, |_, _, _| {});
        let extended = format!("{source}\nvoid afterEdit(int kept) {{ print(kept); }}\n");
        let mut names = Vec::new();
        checked_events(path, &extended, |kind, start, end| {
            if start as usize >= source.len()
                && let E::Name(role) = kind
            {
                names.push((span_text(&extended, start..end), role));
            }
        });
        assert_eq!(
            names,
            [
                ("afterEdit", Role::Declaration(Binding::Function)),
                ("int", Role::Type),
                ("kept", Role::Declaration(Binding::Parameter)),
                ("print", Role::Call),
                ("kept", Role::Value),
            ],
            "{path}"
        );
    });
    assert_eq!(count, 15);
}
