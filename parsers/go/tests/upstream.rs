//! Compare tokens, declarations and precedence with the Go front end offline.

use std::{collections::BTreeSet, fmt::Write, fs, path::Path};

use lumink_parser_go::{
    EventKind, NameRole, Output, ParseOptions, Token, collect, parse,
    reduction::{Reduction, Section},
    span_text,
    token::{LitKind, TokenGroup, TokenKind},
};
use sha2::{Digest, Sha256};

const ROOT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/languages/go/inputs"
);
const MANIFEST: &str = include_str!("../../../tests/languages/go/references/parser/manifest.tsv");

fn sha256(text: &str) -> String {
    let mut hex = String::with_capacity(64);
    for byte in Sha256::digest(text.as_bytes()) {
        write!(hex, "{byte:02x}").unwrap();
    }
    hex
}

struct Fixture {
    path: &'static str,
    source: String,
    tokens: &'static str,
    declarations: &'static str,
    binary: &'static str,
}

fn fixtures(suite: &str) -> Vec<Fixture> {
    let mut paths = BTreeSet::new();
    let mut files = Vec::new();
    for row in MANIFEST.lines().skip(1) {
        let fields: Vec<_> = row.split('\t').collect();
        let [path, group, tokens, declarations, binary] = fields[..] else {
            panic!("invalid fixture row: {row}");
        };
        assert!(paths.insert(path), "duplicate fixture: {path}");
        assert!(matches!(group, "valid" | "recovery"), "{row}");
        if group != suite {
            continue;
        }
        let source = fs::read_to_string(Path::new(ROOT).join(path))
            .unwrap_or_else(|err| panic!("{path}: {err}"));
        files.push(Fixture {
            path,
            source,
            tokens,
            declarations,
            binary,
        });
    }
    files
}

#[test]
fn valid_files_match_go_scanner_and_parser() {
    let files = fixtures("valid");
    assert!(!files.is_empty());
    for file in files {
        let path = file.path;
        let output = check_events(path, &file.source);
        assert_eq!(output.error, None, "{path}: unexpected recovery");
        assert!(output.tokens.iter().all(|t| !t.recovered), "{path}");
        assert_eq!(
            token_hash(&file.source, &output),
            file.tokens,
            "{path}: tokens"
        );
        let (sections, operators) = grammar_hashes(&output);
        assert_eq!(sections, file.declarations, "{path}: declarations");
        assert_eq!(operators, file.binary, "{path}: binary operator order");
    }
}

#[test]
fn malformed_files_preserve_tokens_and_the_following_declaration() {
    let files = fixtures("recovery");
    assert!(!files.is_empty());
    for file in files {
        assert_eq!(
            [file.tokens, file.declarations, file.binary],
            ["-"; 3],
            "{}",
            file.path
        );
        check_events(file.path, &file.source);
        check_recovery(file.path, &file.source);
    }
}

// Both the public callback and the two collection modes must preserve the
// physical token stream, including comments and explicit semicolons.
fn check_events(path: &str, source: &str) -> Output {
    let output = collect(source, ParseOptions { reductions: true }).unwrap();
    let syntax = collect(source, ParseOptions::default()).unwrap();
    assert_eq!(syntax.error, output.error, "{path}");
    assert!(
        syntax.tokens == output.tokens,
        "{path}: reductions changed tokens"
    );

    let mut tokens = output.tokens.iter().map(Token::event);
    let whitespace = |gap: &str| {
        gap.bytes()
            .all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
    };
    let mut end = if source.starts_with('\u{feff}') { 3 } else { 0 };
    let mut first_error = None;
    parse(source, |event| {
        let text = span_text(source, event.span);
        assert!(event.span.start >= end, "{path}: {event:?}");
        assert!(
            whitespace(&source[end as usize..event.span.start as usize]),
            "{path}: gap before {event:?}"
        );
        end = event.span.end;
        if event.kind == EventKind::Error {
            assert!(text.is_empty(), "{path}: {event:?}");
            first_error.get_or_insert(end);
        } else {
            assert!(!text.is_empty(), "{path}: {event:?}");
            assert_eq!(tokens.next(), Some(event), "{path}");
        }
    })
    .unwrap();
    assert!(
        whitespace(&source[end as usize..]),
        "{path}: missing trailing tokens"
    );
    assert_eq!(tokens.next(), None, "{path}");
    assert_eq!(first_error, output.error, "{path}");
    output
}

fn token_hash(source: &str, output: &Output) -> String {
    let mut records = String::new();
    for token in &output.tokens {
        let kind = match token.kind.group() {
            TokenGroup::Comment => "COMMENT",
            TokenGroup::Literal(lit) => match lit {
                LitKind::Ident => "IDENT",
                LitKind::Integer => "INT",
                LitKind::Float => "FLOAT",
                LitKind::Imag => "IMAG",
                LitKind::Rune => "CHAR",
                LitKind::String => "STRING",
            },
            TokenGroup::Keyword(_) | TokenGroup::Operator(_) => span_text(source, token.span),
            TokenGroup::Invalid => "ILLEGAL",
        };
        writeln!(records, "{} {} {kind}", token.span.start, token.span.end).unwrap();
    }
    sha256(&records)
}

fn grammar_hashes(output: &Output) -> (String, String) {
    let mut declarations = String::new();
    let mut binary = String::new();
    let mut add = |kind: &str, id: u32| {
        writeln!(
            declarations,
            "{kind} {}",
            output.tokens[id as usize].span.start
        )
        .unwrap();
    };
    for (section, events) in output.sections() {
        match section {
            Section::Package(id) => add("package", id),
            Section::Import { path, .. } => add("import", path),
            Section::Type(id) => add("type", id),
            Section::Signature { name, method } => {
                add(if method { "method" } else { "func" }, name)
            }
            Section::Body(id) => add("body", id),
            Section::Var(names) | Section::Const(names) => {
                let kind = if matches!(section, Section::Var(_)) {
                    "var"
                } else {
                    "const"
                };
                for id in names.first..=names.last {
                    if output.tokens[id as usize].kind == TokenKind::Ident {
                        add(kind, id);
                    }
                }
            }
        }
        for event in events {
            if let Reduction::Binary(id) = *event {
                writeln!(binary, "{}", output.tokens[id as usize].span.start).unwrap();
            }
        }
    }
    (sha256(&declarations), sha256(&binary))
}

// Upstream diagnostics can be stricter than the grammar needed by an editor.
// A broken file must still allow the next complete declaration to be parsed.
fn check_recovery(path: &str, source: &str) {
    let extended = format!("{source}\nfunc AfterIncompleteInput() {{}}\n");
    let output = check_events(path, &extended);
    let Some((Section::Body(id), _)) = output.sections().last() else {
        panic!("{path}: lost the following function body");
    };
    let name = &output.tokens[id as usize];
    assert!(!name.recovered, "{path}");
    assert_eq!(name.role, Some(NameRole::Function), "{path}");
    assert_eq!(
        span_text(&extended, name.span),
        "AfterIncompleteInput",
        "{path}"
    );
}

#[test]
fn omitted_literal_types_in_assignments_arguments_and_returns() {
    let source =
        include_str!("../../../tests/languages/go/inputs/expressions/omitted-literal-types.go");
    let output = collect(source, ParseOptions { reductions: true }).unwrap();
    assert_eq!(output.error, None);
    let keys: Vec<_> = output
        .tokens
        .iter()
        .filter(|t| t.role == Some(NameRole::Key))
        .map(|t| span_text(source, t.span))
        .collect();
    assert_eq!(keys, ["R", "G", "B", "R", "G"]);
}
