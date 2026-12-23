//! Compare against the Lua parser offline and check other dialects with EmmyLua.

use std::{collections::BTreeSet, fmt::Write, fs, path::Path};

use lumink_parser_lua::{
    Event, EventKind, LuaVersion, Output, ParseOptions, Role, TokenKind, collect,
    parse_with_options, reduction::ReductionKind, span_text,
};
use sha2::{Digest, Sha256};

const ROOT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/languages/lua/inputs"
);
const MANIFEST: &str = include_str!("../../../tests/languages/lua/references/parser/manifest.tsv");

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
        let [path, group, tokens, names, operators] = fields[..] else {
            panic!("invalid manifest row {row}");
        };
        assert!(paths.insert(path), "duplicate fixture {path}");
        assert!(matches!(group, "valid" | "recovery" | "dialect"), "{row}");
        if group == suite {
            let source = fs::read_to_string(Path::new(ROOT).join(path)).unwrap();
            check(path, &source, [tokens, names, operators]);
            count += 1;
        }
    }
    count
}

// Exercise streaming without reductions as well as collecting both streams.
fn checked_events(path: &str, source: &str, version: LuaVersion) -> Output {
    let options = ParseOptions {
        version,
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
        let output = checked_events(path, source, LuaVersion::Lua54);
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
    assert!(count > 0);
}

#[test]
fn malformed_chunks_keep_tokens_and_the_next_binding() {
    let count = fixtures("recovery", |path, source, hashes| {
        assert_eq!(hashes, ["-"; 3], "{path}");
        checked_events(path, source, LuaVersion::Lua54);
        let extended = format!("{source}\nlocal kept = print\nreturn kept");
        let output = checked_events(path, &extended, LuaVersion::Lua54);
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
    assert!(count > 0);
}

#[test]
fn other_dialects_match_token_boundaries() {
    use emmylua_parser::{LexerConfig, LuaLanguageLevel as Level, LuaLexer, LuaTokenKind, Reader};
    let count = fixtures("dialect", |path, source, hashes| {
        assert_eq!(hashes, ["-"; 3], "{path}");
        let (version, level) = match path {
            "dialects/dialect-51.lua" => (LuaVersion::Lua51, Level::Lua51),
            "dialects/dialect-52.lua" => (LuaVersion::Lua52, Level::Lua52),
            "dialects/dialect-53.lua" => (LuaVersion::Lua53, Level::Lua53),
            "dialects/dialect-55.lua" => (LuaVersion::Lua55, Level::Lua55),
            "dialects/dialect-jit.lua" => (LuaVersion::LuaJit, Level::LuaJIT),
            _ if path.starts_with("upstream/lua55/") => (LuaVersion::Lua55, Level::Lua55),
            _ => panic!("unknown Lua dialect: {path}"),
        };
        let output = checked_events(path, source, version);
        let reference = LuaLexer::new(Reader::new(source), LexerConfig::new(level), None)
            .tokenize()
            .into_iter()
            .filter(|token| {
                !matches!(
                    token.kind,
                    LuaTokenKind::TkWhitespace | LuaTokenKind::TkEndOfLine | LuaTokenKind::TkEof
                )
            })
            .map(|token| {
                let start = token.range.start_offset as u32;
                (start, start + token.range.length as u32)
            })
            .collect::<Vec<_>>();
        let actual = output
            .events()
            .iter()
            .filter_map(|event| {
                matches!(event.kind, EventKind::Token(..))
                    .then_some((event.span.start, event.span.end))
            })
            .collect::<Vec<_>>();
        assert!(actual == reference, "{path}: token boundaries");
    });
    assert!(count > 0);
}
