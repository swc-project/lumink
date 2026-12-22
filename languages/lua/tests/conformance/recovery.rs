use lumink_core::Language;
use lumink_language_lua::{Lua, LuaVersion};
use lumink_parser_lua::span_text;

use super::support::check_modes;

#[test]
fn incomplete_documents_while_typing() {
    for source in [
        "#😀\nlocal 变量 <const> = { [\"\\😀\"] = [==[名]==] }\nreturn 变量",
        "---@param value\n---| string\r\n--- \nlocal function f(value) return value end",
        "global <const> *\nglobal value = 1\nglobal function f(...args) return args.n, value end",
        "local <const> name, f<close> = '😀', nil\nreturn name",
        "---@return 'done'  \nlocal kept=print",
        "---@type \"é\"\t\nlocal kept=print",
        "--- @param x string\nlocal function f(x, ...) return f(x..'😀') end",
        "function T:run(t) for k,v in pairs(t) do self[k] = v() end end",
        "local t = function(a) return {x = 1, [a] = a} end; t(1).x = f()",
        "::again:: repeat local n = 1 until n > 0; goto again",
        "local function -- name\nf(a, -- parameter\nb) -- body\nreturn a,b end",
        "--[==[long 😀]==]\nlocal k = 'a\\z  \n b'; print(k)",
    ] {
        for (end, _) in source.char_indices() {
            check_modes("prefix", &source[..end], LuaVersion::default());
        }
        check_modes("document", source, LuaVersion::default());
    }
}

#[test]
fn long_chains_and_deep_blocks_reach_the_public_collector() {
    for source in [
        format!("return t{}()", ".field".repeat(10_000)),
        format!("return {}x", "f(".repeat(10_000)),
        format!("{}return 1", "do ".repeat(10_000)),
        format!("---@type {}string\nlocal kept = 1", "(".repeat(10_000)),
        format!("---@type {}T\nlocal kept = 1", "keyof ".repeat(10_000)),
        format!(
            "---@type {}nil\nlocal kept\nreturn kept",
            "fun()|".repeat(4_000)
        ),
    ] {
        check_modes("document", &source, LuaVersion::default());
    }
}

#[test]
fn malformed_input_preserves_later_declarations_and_calls() {
    for prefix in [
        "local t = [==[\nunfinished 😶\n".to_owned(),
        "--[=[ unfinished comment\r\n".to_owned(),
        "local t = 'oops\n".to_owned(),
        "local t = { [k] =\n".to_owned(),
        "function t:f(a,\n".to_owned(),
        "for k,v in pairs(t) do v.\n".to_owned(),
        "local t = f(,)\n".to_owned(),
        format!("local t = {}x\n", "f(".repeat(10_000)),
        format!("{}x = 1\n", "do ".repeat(10_000)),
    ] {
        verify_following_call(&prefix, LuaVersion::default());
    }
}

pub(super) fn verify_following_call(prefix: &str, version: LuaVersion) {
    let source = format!("{prefix}local kept = print\nkept('ok')");
    let [tokens, _] = check_modes("following call", &source, version);
    let names: Vec<_> = tokens
        .semantic_tokens()
        .iter()
        .filter(|t| span_text(&source, t.range) == "kept")
        .map(|t| {
            (
                tokens.metadata().legend.token_types[t.kind.0 as usize],
                t.modifiers,
            )
        })
        .collect();
    assert_eq!(names, [("function", 1), ("function", 0)], "{prefix:?}");
    let call = source.rfind("kept").unwrap() as u32;
    assert!(
        tokens
            .captures()
            .unwrap()
            .iter()
            .any(|c| c.range.start == call
                && tokens.metadata().capture_names[c.kind.0 as usize] == "function")
    );
}

#[test]
fn damaged_declarations_do_not_shadow_the_next_statement() {
    for prefix in [
        "local print =",
        "local print, = 1",
        "local print = { key =",
        "local print = 'unfinished",
        "local function print(argument,",
        "function bad(print,",
        "for print in",
        "for print",
    ] {
        let source = format!("{prefix}\nlocal kept = print\nreturn kept");
        for version in LuaVersion::ALL {
            let [doc, _] = check_modes(prefix, &source, version);
            let kept: Vec<_> = doc
                .semantic_tokens()
                .iter()
                .filter(|t| span_text(&source, t.range) == "kept")
                .map(|t| {
                    (
                        doc.metadata().legend.token_types[t.kind.0 as usize],
                        t.modifiers,
                    )
                })
                .collect();
            assert_eq!(
                kept,
                [("function", 1), ("function", 0)],
                "{version:?} {prefix}"
            );
        }
    }
}

#[test]
fn recovery_preserves_the_enclosing_function_and_earlier_bindings() {
    let source = "local f = function(arg)\nlocal ok = print\nlocal ok = t.\nreturn ok\nend\nlocal copy = f()";
    check_modes("nested recovery", source, LuaVersion::Lua54);
    let mut lua = Lua::default();
    let tokens = lua.collect_semantic_tokens(source).unwrap();
    for name in ["f", "ok", "copy"] {
        let token = tokens
            .iter()
            .rfind(|t| span_text(source, t.range) == name)
            .unwrap();
        assert_eq!(
            lua.metadata().legend.token_types[token.kind.0 as usize],
            "function",
            "{name}"
        );
    }
}
