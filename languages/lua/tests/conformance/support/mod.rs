use std::{collections::BTreeMap, convert::Infallible, fs, path::Path};

use lumink_core::{
    ByteRange, Capture, CaptureId, Language, LanguageMetadata, Mode, SemanticToken, Style,
    SyntaxMode, Theme, TokenStreams, TokenizedDocument, tokenize_with_syntax,
};
use lumink_language_lua::{Lua, LuaVersion};
use lumink_parser_lua::span_text;

pub use lumink_test_support::palette;

pub const EXTRA_ROLES: &[&str] = &[
    "preproc",
    "keyword.operator",
    "function.definition",
    "variable.member",
    "keyword.modifier",
    "keyword.type",
    "keyword.function",
    "keyword.directive",
];

pub fn style(role: &str) -> Style {
    if let Some(index) = EXTRA_ROLES.iter().position(|name| *name == role) {
        Style {
            foreground: Some([(palette::SYNTAX_KEYS.len() + index + 2) as u8, 0, 0, 255]),
            ..Style::default()
        }
    } else {
        palette::style(role)
    }
}

pub fn theme() -> Theme<'static> {
    let syntax: BTreeMap<_, _> = palette::SYNTAX_KEYS
        .iter()
        .chain(EXTRA_ROLES)
        .map(|&name| (name, style(name)))
        .collect();
    assert_eq!(
        syntax.len(),
        palette::SYNTAX_KEYS.len() + EXTRA_ROLES.len(),
        "diagnostic roles must not shadow the shared palette"
    );
    Theme {
        document_style: style("base").into(),
        styles: syntax
            .into_iter()
            .map(|(name, style)| (name, style.into()))
            .collect(),
        ..Theme::default()
    }
}

pub fn role(style: Style) -> &'static str {
    std::iter::once("base")
        .chain(palette::SYNTAX_KEYS.iter().copied())
        .chain(EXTRA_ROLES.iter().copied())
        .find(|name| self::style(name) == style)
        .expect("distinct diagnostic style")
}

pub fn fixtures() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests")
}

pub fn source(file: &str) -> String {
    fs::read_to_string(fixtures().join("inputs").join(file)).unwrap()
}

pub fn language(file: &str) -> Lua {
    Lua::new(match file {
        "dialect-51.lua" => LuaVersion::Lua51,
        "dialect-52.lua" => LuaVersion::Lua52,
        "dialect-53.lua" => LuaVersion::Lua53,
        "dialect-jit.lua" => LuaVersion::LuaJit,
        _ => LuaVersion::Lua54,
    })
}

pub fn zed_captures(file: &str) -> Vec<Capture> {
    let folder = fixtures().join("snapshots/zed");
    let lua = read_captures(&folder.join(format!("{file}.tsv")));
    let injection = folder.join(format!("{file}.emmyluadoc.tsv"));
    if !injection.exists() {
        return lua;
    }
    // Each query snapshot is already ordered. Lua wins ties in emission order.
    let mut docs = read_captures(&injection).into_iter().peekable();
    let mut captures = Vec::new();
    for capture in lua {
        let key = |c: &Capture| (c.range.start, std::cmp::Reverse(c.range.end));
        while let Some(doc) = docs.next_if(|doc| key(doc) < key(&capture)) {
            captures.push(doc);
        }
        captures.push(capture);
    }
    captures.extend(docs);
    captures
}

fn read_captures(path: &Path) -> Vec<Capture> {
    let metadata = Lua::default().metadata();
    let rows = fs::read_to_string(path).unwrap();
    rows.lines()
        .filter(|row| !row.starts_with('#'))
        .map(|row| {
            let columns: Vec<_> = row.split('\t').collect();
            let [start, end, name, _pattern] = columns[..] else {
                panic!("invalid Zed capture {row}")
            };
            let kind = metadata
                .capture_names
                .iter()
                .position(|capture| *capture == name)
                .expect("Zed capture declared by adapter");
            Capture {
                range: (start.parse().unwrap()..end.parse().unwrap()).into(),
                kind: CaptureId(kind as u32),
            }
            // The raw fixture retains Zed's zero-width synthetic missing-end capture.
            // It has no painted bytes and cannot enter the core's validated stream.
        })
        .filter(|capture| !capture.range.is_empty())
        .collect()
}

pub struct Reference {
    pub captures: Vec<Capture>,
    pub semantic: Vec<SemanticToken>,
}

impl Language for Reference {
    type Error = Infallible;
    fn metadata(&self) -> &'static LanguageMetadata {
        Lua::default().metadata()
    }
    fn collect_tokens(&mut self, _: &str, mode: Mode) -> Result<TokenStreams, Self::Error> {
        Ok(match mode {
            Mode::SyntaxOnly | Mode::Combined => TokenStreams::Zed {
                captures: self.captures.clone(),
                semantic: self.semantic.clone(),
            },
            Mode::SemanticOnly => TokenStreams::SemanticOnly {
                semantic: self.semantic.clone(),
            },
        })
    }
}

pub(super) fn disjoint(source: &str, ranges: impl Iterator<Item = ByteRange>) {
    let mut end = 0;
    for range in ranges {
        assert!(
            end <= range.start && !span_text(source, range).is_empty(),
            "{end} then {range:?}"
        );
        end = range.end;
    }
}

/// Check both modes and return the combined Zed and VS Code documents.
pub(super) fn check_modes<'s>(
    file: &str,
    source: &'s str,
    version: LuaVersion,
) -> [TokenizedDocument<'s>; 2] {
    let mut lua = Lua::new(version);
    let raw = lua.collect_semantic_tokens(source).unwrap();
    disjoint(source, raw.iter().map(|token| token.range));
    [SyntaxMode::Zed, SyntaxMode::Vscode].map(|syntax| {
        let mut project = |mode| {
            tokenize_with_syntax(&mut lua, source, mode, syntax)
                .unwrap_or_else(|err| panic!("{file} {version:?} {syntax:?} {mode:?} {err}"))
        };
        let bare = project(Mode::SyntaxOnly);
        let combined = project(Mode::Combined);
        assert!(bare.semantic_tokens().is_empty(), "{file} {syntax:?}");
        assert_eq!(
            combined.semantic_tokens(),
            raw,
            "{file} {version:?} {syntax:?}"
        );
        match syntax {
            SyntaxMode::Zed => assert_eq!(
                bare.captures().unwrap(),
                combined.captures().unwrap(),
                "{file} {version:?}"
            ),
            SyntaxMode::Vscode => {
                let runs = combined.vscode_syntax().unwrap();
                assert!(
                    runs.runs().eq(bare.vscode_syntax().unwrap().runs()),
                    "{file} {version:?}"
                );
                disjoint(source, runs.runs().map(|(range, _)| range));
            }
        }
        combined
    })
}
