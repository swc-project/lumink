//! Exercise the public projections on complete files and edited snippets.

use std::{fs, path::Path};

use lumink_core::{Language, Mode, TokenStreams};
use lumink_language_lua::{Lua, LuaVersion};
use lumink_parser_lua::span_text;

use super::support::{check_modes, disjoint};

#[test]
fn official_lua_scripts_keep_both_projections_and_bindings() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../parsers/lua/tests/fixtures/lua");
    let manifest = fs::read_to_string(root.join("manifest.tsv")).unwrap();
    for row in manifest.lines().skip(1) {
        let mut fields = row.split('\t');
        let path = fields.next().unwrap();
        let source = fs::read_to_string(root.join(path)).unwrap();
        if fields.next() == Some("recovery") {
            super::recovery::verify_following_call(&format!("{source}\n"), LuaVersion::default());
        }
        check_modes(path, &source, LuaVersion::default());
    }
}

#[test]
fn binding_order_and_comment_owners() {
    for source in [
        "local x = function() end; do local x = x; local y = function() return x end; y()() end",
        "local f = function() return f end; local function g() return g end; local v = g()",
        "local x=print; repeat local x=1; (function() return x end)() until x; return x",
        "local a = {}; function a:b(t) self.fn=t; return self end; a:b(a).fn()",
        "local a,b = {},print; a.b,b = b,a; local k = a.b; local v = b['b']; return k,v",
        r#"local t = {['\x61']=print,['\098']=print,['\u{540d}']=print,[0x1]=print, ['1']=false}; local a,b,c,d,e=t.a,t.b,t.名,t[1],t['1']"#,
        "local t = {foo=print}; for _,v in pairs(t) do local copy = v end",
        "---@type Later\nlocal v\nlocal f = v.run\n---@class Later\n---@field run fun()\nlocal Later = {}",
        "local f ---@type fun()\nlocal g = f\n---@meta\nx = g",
        "--- @language sql\nlocal sql = [=[select 1]=]\n--[[@as fun()]]\nreturn sql",
        "--- @type fun()  \r\nlocal 变量 = print\r\nreturn 变量",
        "--  \nlocal a\n---@class Foo  \n---@field x fun()  \nlocal foo = {}",
        "local t={}; t.fn = function(x) return x end; t.fn 's'; t:fn {1}; t.fn [[x]]",
    ] {
        check_modes(source, source, LuaVersion::Lua54);
    }
}

#[test]
fn pending_names_keep_source_order_without_changing_visibility() {
    let source = r#"
local x = print
do
    local x, t = x, {run = function(arg) return x(arg) end}
    for k, v in pairs(t) do
        t:run( -- argument
            x(k), v)
    end
end
return x
"#;
    let [doc, _] = check_modes("initializer", source, LuaVersion::default());
    let tokens = doc.semantic_tokens();
    disjoint(source, tokens.iter().map(|token| token.range));
    let names: Vec<_> = tokens
        .iter()
        .map(|token| span_text(source, token.range))
        .collect();
    assert_eq!(
        names.join(" "),
        "x print x t x run arg x arg k v pairs t t : run -- argument x k v x"
    );
    for token in tokens.iter().filter(|t| span_text(source, t.range) == "x") {
        assert_eq!(
            doc.metadata().legend.token_types[token.kind.0 as usize],
            "function",
            "the initializer reads the outer function"
        );
    }
}

#[test]
fn long_concatenations_keep_the_enclosing_bindings() {
    let source = format!(
        "local x = 'a'\nlocal function f() return {}x end\nreturn f()",
        "x .. ".repeat(128)
    );
    let [doc, _] = check_modes("concatenations", &source, LuaVersion::default());
    let types = doc.metadata().legend.token_types;
    let mut captured = 0;
    for token in doc.semantic_tokens() {
        match span_text(&source, token.range) {
            "x" => {
                assert_eq!(types[token.kind.0 as usize], "variable");
                captured += 1;
            }
            "f" => assert_eq!(types[token.kind.0 as usize], "function"),
            other => panic!("unexpected name {other}"),
        }
        assert!(matches!(token.modifiers, 0 | 1));
    }
    assert_eq!(captured, 130);
}

#[test]
fn semantic_requests_select_no_syntax_collector() {
    let source = "---@class Record\n---@field run fun()\nconst record = {}\nrecord?.run()";
    let mut lua = Lua::new(LuaVersion::LuaJit);
    let [combined, _] = check_modes("jit", source, LuaVersion::LuaJit);
    for stream in [
        lua.collect_tokens(source, Mode::SemanticOnly).unwrap(),
        lua.collect_vscode_tokens(source, Mode::SemanticOnly)
            .unwrap()
            .unwrap(),
    ] {
        let TokenStreams::SemanticOnly { semantic } = stream else {
            panic!("unexpected syntax projection")
        };
        assert_eq!(semantic, combined.semantic_tokens());
    }
}
