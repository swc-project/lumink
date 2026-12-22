//! Highlight the extended dialect separately from the standard Lua fixtures.

use lumink_core::{Language, Mode, SyntaxMode, tokenize_with_syntax};
use lumink_language_lua::{Lua, LuaVersion};
use lumink_parser_lua::span_text;

const JIT: LuaVersion = LuaVersion::LuaJit;

#[test]
fn extended_syntax_and_annotations_retain_binding_and_value_flow() {
    let source = r#"---@class Box
---@field run fun()
const box = {}
const height = 1_000
local key = "run"
local selected = flag ? box?.run : nil
local fallback = box?.[key] ?? print
local make = |height| -> do return || -> height end
local id = value -> value
const function recurse() return recurse end
local count = 1
count += print
while !flag && count != 0 do continue end
box?.:start()
box.run?.()
return selected, fallback, make, height, count, id, recurse"#;
    let mut lua = Lua::new(JIT);
    let semantic = lua.collect_semantic_tokens(source).unwrap();
    let roles = |word: &str| {
        semantic
            .iter()
            .filter(|t| span_text(source, t.range) == word)
            .map(|t| {
                (
                    lua.metadata().legend.token_types[t.kind.0 as usize],
                    t.modifiers,
                )
            })
            .collect::<Vec<_>>()
    };
    for word in ["const", "continue", "?", "?.", "->"] {
        assert!(roles(word).is_empty(), "{word}");
    }
    assert_eq!(
        roles("height"),
        [
            ("variable", 4),
            ("parameter", 1),
            ("parameter", 0),
            ("variable", 4)
        ]
    );
    assert_eq!(roles("value"), [("parameter", 1), ("parameter", 0)]);
    assert_eq!(
        roles("count"),
        [
            ("variable", 1),
            ("variable", 0),
            ("variable", 0),
            ("variable", 0)
        ]
    );
    assert_eq!(roles("start"), [("method", 0)]);
    assert_eq!(roles("key"), [("variable", 1), ("variable", 0)]);
    for word in ["selected", "fallback", "make", "id", "recurse"] {
        assert_eq!(roles(word).last(), Some(&("function", 0)), "{word}");
    }
    for mode in [Mode::SyntaxOnly, Mode::Combined] {
        for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
            let doc = tokenize_with_syntax(&mut lua, source, mode, syntax).unwrap();
            let expected = if mode == Mode::Combined {
                semantic.as_slice()
            } else {
                &[]
            };
            assert_eq!(doc.semantic_tokens(), expected);
            for word in ["const", "continue", "?.", "??", "->", "&&", "!=", "+="] {
                let at = source.find(word).unwrap() as u32;
                let range = (at..at + word.len() as u32).into();
                if let Some(captures) = doc.captures() {
                    assert!(
                        captures.iter().any(|c| c.range == range
                            && matches!(
                                doc.metadata().capture_names[c.kind.0 as usize],
                                "operator" | "keyword" | "keyword.control"
                            )),
                        "{word}"
                    );
                }
                if let Some(projection) = doc.vscode_syntax() {
                    assert!(
                        projection.runs().any(|(r, scopes)| r == range
                            && scopes.iter_rev().any(|scope| scope.starts_with("keyword."))),
                        "{word}"
                    );
                }
            }
        }
    }
}

#[test]
fn incomplete_short_forms_recover_before_the_next_declaration() {
    for prefix in [
        "const a = x ->",
        "local f = |x,",
        "return test ? a :",
        "a?.",
        "n += ",
        "local a = b ??",
    ] {
        super::recovery::verify_following_call(&format!("{prefix}\n"), JIT);
    }
}

#[test]
fn empty_parameter_bars_and_boolean_or_use_distinct_roles() {
    let source = "const choose = || -> a || b";
    let mut lua = Lua::new(JIT);
    let start = source.find("||").unwrap() as u32;
    let op = source.rfind("||").unwrap() as u32;
    let doc = tokenize_with_syntax(&mut lua, source, Mode::SyntaxOnly, SyntaxMode::Zed).unwrap();
    let captures = doc.captures().unwrap();
    for (at, role) in [(start, "punctuation.bracket"), (op, "operator")] {
        assert!(captures.iter().any(|c| c.range == (at..at + 2).into()
            && doc.metadata().capture_names[c.kind.0 as usize] == role));
    }
    let doc = tokenize_with_syntax(&mut lua, source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap();
    let syntax = doc.vscode_syntax().unwrap();
    for (at, role) in [
        (start, "punctuation.definition.parameters.begin.lua"),
        (start + 1, "punctuation.definition.parameters.finish.lua"),
        (op, "keyword.operator.logical.lua"),
    ] {
        assert!(
            syntax
                .runs()
                .any(|(r, stack)| r.start == at && stack.iter_rev().any(|name| name == role))
        );
    }
}
