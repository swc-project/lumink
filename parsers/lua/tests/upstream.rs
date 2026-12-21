//! Compare against Lua 5.4.8. Only refreshing fixtures uses the C toolchain.

use std::{collections::BTreeSet, fmt::Write, fs, path::Path};

use lumink_parser_lua::{
    Event, EventKind, LuaVersion, Output, ParseOptions, Role, TokenKind, collect,
    parse_with_options, reduction::ReductionKind, span_text,
};
use sha2::{Digest, Sha256};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/lua");
const MANIFEST: &str = include_str!("fixtures/lua/manifest.tsv");

fn digest(text: &str) -> String {
    let mut hex = String::with_capacity(64);
    for byte in Sha256::digest(text.as_bytes()) {
        write!(hex, "{byte:02x}").unwrap();
    }
    hex
}

fn fixtures(suite: &str, mut check: impl FnMut(&str, &str, [&str; 3])) -> usize {
    let mut paths = BTreeSet::new();
    let mut count = 0;
    for row in MANIFEST.lines().skip(1) {
        let fields = row.split('\t').collect::<Vec<_>>();
        let [path, group, hash, tokens, names, operators] = fields[..] else {
            panic!("invalid manifest row {row}");
        };
        assert!(paths.insert(path), "duplicate fixture {path}");
        if group == suite {
            let source = fs::read_to_string(Path::new(ROOT).join(path)).unwrap();
            assert_eq!(digest(&source), hash, "{path} source");
            check(path, &source, [tokens, names, operators]);
            count += 1;
        }
    }
    assert_eq!(paths.len(), 22);
    count
}

// Exercise streaming without reductions as well as collecting both streams.
fn checked_events(path: &str, source: &str) -> Output {
    let options = ParseOptions {
        version: LuaVersion::Lua54,
        reductions: false,
    };
    let output = collect(
        source,
        ParseOptions {
            reductions: true,
            ..options
        },
    )
    .unwrap();
    let mut events = output.events().iter();
    let mut end = 0;
    parse_with_options(source, options, &mut |event: Event| {
        assert_eq!(events.next(), Some(&event), "{path}");
        let text = span_text(source, event.span);
        if let EventKind::Token(..) = event.kind {
            assert!(
                end <= event.span.start && !text.is_empty(),
                "{path} {event:?}"
            );
            let gap = span_text(source, end..event.span.start);
            assert!(gap.trim().is_empty(), "{path} missing {gap:?}");
            end = event.span.end;
        }
    })
    .unwrap();
    assert!(events.next().is_none(), "{path}");
    assert!(source[end as usize..].trim().is_empty(), "{path}");
    output
}

#[test]
fn valid_scripts_match_lua_scanner_name_roles_and_precedence() {
    let count = fixtures("valid", |path, source, [tokens, roles, operators]| {
        let output = checked_events(path, source);
        let mut physical = String::new();
        let mut names = String::new();
        let mut order = String::new();
        for event in output.events() {
            assert!(
                !matches!(event.kind, EventKind::Error(_)) && !event.recovered,
                "{path} unexpected recovery {event:?}"
            );
            let EventKind::Token(kind, role) = event.kind else {
                continue;
            };
            let (start, end) = (event.span.start, event.span.end);
            writeln!(physical, "{start} {end} {kind:?}").unwrap();
            if kind == TokenKind::Name {
                // Lua parses the base name or field before deciding
                // whether another suffix follows it.
                let role = match role {
                    Role::Callee | Role::Function => Role::Variable,
                    Role::FieldCallee | Role::FieldFunction => Role::Field,
                    other => other,
                };
                writeln!(names, "{role:?} {start}").unwrap();
            }
        }
        for step in output.reductions() {
            let kind = match step.kind {
                ReductionKind::Unary(_) => "Unary",
                ReductionKind::Binary(_) => "Binary",
                _ => continue,
            };
            writeln!(order, "{kind} {}", step.span.start).unwrap();
        }
        assert_eq!(digest(&physical), tokens, "{path} token kinds and ranges");
        assert_eq!(digest(&names), roles, "{path} name roles and positions");
        assert_eq!(digest(&order), operators, "{path} operator order");
    });
    assert_eq!(count, 12);
}

#[test]
fn malformed_chunks_keep_tokens_and_the_next_binding() {
    let count = fixtures("recovery", |path, source, hashes| {
        assert_eq!(hashes, ["-"; 3], "{path}");
        checked_events(path, source);
        let extended = format!("{source}\nlocal kept = print\nreturn kept");
        let output = checked_events(path, &extended);
        let kept = output
            .events()
            .iter()
            .filter_map(|event| {
                if let EventKind::Token(TokenKind::Name, role) = event.kind
                    && span_text(&extended, event.span) == "kept"
                {
                    assert!(!event.recovered, "{path} {event:?}");
                    return Some(role);
                }
                None
            })
            .collect::<Vec<_>>();
        assert_eq!(kept, [Role::Local, Role::Variable], "{path}");
        assert!(
            output
                .reductions()
                .any(|step| matches!(step.kind, ReductionKind::Binding { .. })
                    && span_text(&extended, step.span) == "kept"),
            "{path}"
        );
    });
    assert_eq!(count, 10);
}
