use lumink_core::{Language, Mode, tokenize};
use lumink_language_lua::Lua;
use lumink_parser_lua::span_text;

#[test]
fn literal_field_keys_do_not_alias_element_summaries_or_numeric_keys() {
    for source in [
        "local record = { callback = function() end, [\"*\"] = 0 }\nlocal selected = record[\"*\"]\nselected()\n",
        "local record = { [1] = function() end, [\"[1]\"] = 0 }\nlocal selected = record[\"[1]\"]\nselected()\n",
    ] {
        let document = tokenize(&mut Lua::default(), source, Mode::Combined).unwrap();
        let position = source.rfind("selected()").unwrap() as u32;
        let token = document
            .semantic_tokens()
            .iter()
            .find(|t| t.range.start == position)
            .unwrap();
        assert_eq!(
            document.metadata().legend.token_types[token.kind.0 as usize],
            "variable",
            "{source}"
        );
    }
}

fn expect_reference(source: &str, name: &str, expected: &str) {
    let mut lua = Lua::default();
    let position = source.rfind(name).unwrap() as u32;
    for mode in [Mode::SemanticOnly, Mode::Combined] {
        let document = tokenize(&mut lua, source, mode).unwrap();
        let token = document
            .semantic_tokens()
            .iter()
            .find(|t| t.range.start == position && t.range.end == position + name.len() as u32)
            .unwrap_or_else(|| panic!("{source} missing {name}"));
        assert_eq!(
            document.metadata().legend.token_types[token.kind.0 as usize],
            expected,
            "{source}"
        );
    }
}

#[test]
fn table_keys_follow_lua_byte_strings_and_ignore_inter_token_space() {
    for source in [
        r#"local t = {[ 'key' ] = print}; local f = t.key; return f"#,
        "local t = {[ 1 ] = print}; local f = t[1]; return f",
        "local t = {[ [=[\nabc\r\ndef]=] ] = print}; local f = t['abc\\ndef']; return f",
        r#"local t = {["\195\169"] = print}; local f = t["é"]; return f"#,
        r#"local t = {["\xFF"] = print}; local f = t["\255"]; return f"#,
        "local t = {[ 1 ] = print}; for _, f in pairs(t) do f() end",
        "local key = 1; local t = {[ key ] = print}; for _, f in pairs(t) do f() end",
    ] {
        expect_reference(source, "f", "function");
    }
    expect_reference(
        r#"local t = {["\xFF"] = print}; local f = t["ÿ"]; return f"#,
        "f",
        "variable",
    );
    expect_reference(
        "local key = 1; local t = {[ key ] = print}",
        "key",
        "variable",
    );
    expect_reference(
        "local function key() return 1 end; local t = {[ key()+1 ] = print}",
        "key",
        "function",
    );
}

#[test]
fn a_shadowed_standard_function_uses_the_bound_function_result() {
    expect_reference(
        "local function assert(x) return 1 end; local f = assert(print); return f",
        "f",
        "variable",
    );
    expect_reference(
        "local function setmetatable(x) return print end; local f = setmetatable({}); return f",
        "f",
        "function",
    );
    expect_reference(
        "local function pairs(t) return next,{1} end; local t={print}; for _,v in pairs(t) do local f=v end",
        "v",
        "variable",
    );
}

#[test]
fn annotation_values_reach_lua_references() {
    for source in [
        "---@type Later\nlocal obj\nlocal selected=obj.run\n---@class Later\n---@field run fun()\nlocal Later={}\nreturn selected",
        "---@class Base\n---@field run fun()\nlocal Base={}\n---@class Sub: Base\nlocal Sub={}\nlocal selected=Sub.run\nreturn selected",
        "---@alias Choice\n---| nil\n---| fun()\n---@type Choice\nlocal selected\nreturn selected",
        "---@type {\n--- first: fun(): string,\n--- second: fun()\n--- }\nlocal obj\nlocal selected=obj.second\nreturn selected",
        "---@type fun()\n--[=[notes]=]\nlocal selected\nreturn selected",
        "---@type {call: fun(): string, next: fun()}\nlocal obj\nlocal selected=obj.next\nreturn selected",
        "---@type table<string, fun()>\nlocal callbacks\nfor _, selected in pairs(callbacks) do selected() end",
        "---@return fun()\nlocal function make() end\nlocal selected=make()\nreturn selected",
        "---@param selected fun()\nlocal function invoke(selected) return selected end",
    ] {
        expect_reference(source, "selected", "function");
    }
    expect_reference(
        "---@type fun()\n\nlocal selected\nreturn selected",
        "selected",
        "variable",
    );
}

#[test]
fn assertions_change_only_the_attached_expression() {
    for expression in ["x", "obj.run", "make()", "obj[1]", "(x)"] {
        let source = format!(
            "local x, obj = 1, {{}}\nlocal function make() end\n\
             local selected = {expression} --[=[@as fun()]=]\n\
             local later = {expression}\nreturn selected, later"
        );
        expect_reference(&source, "selected", "function");
        expect_reference(&source, "later", "variable");
    }
    let source = "---@class Task\n---@field run fun()\nlocal x\n\
                  local obj = x --[[@as Task]]\nlocal selected=obj.run\nreturn selected";
    expect_reference(source, "selected", "function");
    expect_reference(source, "run", "method");
}

#[test]
fn casts_are_local_and_preserve_previous_uses() {
    let source = "local x=1\ndo\n---@cast x fun()\nend\nlocal selected=x";
    expect_reference(source, "selected", "variable");
    expect_reference(
        "local x=print\n---@cast x +\nlocal selected=x",
        "selected",
        "function",
    );
    expect_reference("local selected=print --[[@as ]]", "selected", "function");
    let source = "local x=1\nlocal before=x\ndo\n---@cast x +fun()\n\
                  local inside=x\ninside()\nend\nlocal after=x\nreturn before, after";
    expect_reference(source, "inside", "function");
    expect_reference(source, "before", "variable");
    expect_reference(source, "after", "variable");
    let source = "local x=1\n---@cast x fun()\nlocal alias=x\nreturn alias";
    expect_reference(source, "alias", "function");
    let source = "---@class Task\nlocal M={}\n---@cast M Task & fun(): fun()\n\
                  local selected=M()\nreturn M,selected";
    expect_reference(source, "M", "class");
    expect_reference(source, "selected", "function");
}

#[test]
fn declared_call_results_follow_lua_list_adjustment() {
    expect_reference(
        "---@alias A fun(): boolean\n---@alias B fun(): integer\n---@type A & B\nlocal selected",
        "selected",
        "function",
    );
    for declaration in [
        "---@return integer, fun()\nlocal function make() end",
        "---@return integer n\n---@return fun() callback\nlocal function make() end",
        "---@type fun(): integer, fun()\nlocal make",
        "---@type fun(): (integer, fun())\nlocal make",
        "---@type fun(): n: integer, callback: fun()\nlocal make",
        "---@type fun(): (n: integer, callback: fun())\nlocal make",
    ] {
        for list in [
            "local n, selected = make()",
            "local n, selected\nn, selected = make()",
            "local a,n,selected=0,make()",
        ] {
            expect_reference(
                &format!("{declaration}\n{list}\nreturn selected"),
                "selected",
                "function",
            );
        }
        for list in ["local n,selected=(make())", "local n,selected=make(),0"] {
            expect_reference(
                &format!("{declaration}\n{list}\nreturn selected"),
                "selected",
                "variable",
            );
        }
    }
    for tag in ["param ...", "vararg"] {
        let source = format!(
            "---@{tag} fun()\nlocal function f(...) local a,selected=...; return selected end"
        );
        expect_reference(&source, "selected", "function");
    }
    let source = "---@overload fun(): fun()\nlocal function make() end\nlocal selected=make()";
    expect_reference(source, "selected", "function");
    let source = "---@overload fun(x:string): fun()\n---@overload fun(x:number): string\n\
                  local function make(x) end\nlocal selected=make(1)";
    expect_reference(source, "selected", "variable");
    let source = "---@class Obj\n---@operator call: fun()\nlocal Obj={}\n\
                  local item=Obj\nlocal selected=item()\nreturn item,selected";
    expect_reference(source, "item", "variable");
    expect_reference(source, "selected", "function");
}

#[test]
fn function_initializers_inherit_their_declarations_signature() {
    for source in [
        "---@param arg fun()\n---@return fun()\nlocal f=function(arg) return arg end\nlocal selected=f()",
        "local f\n---@return fun()\nf=function() end\nlocal selected=f()",
        "local obj={\n---@return fun()\nf=function() end }\nlocal selected=obj.f()",
    ] {
        expect_reference(source, "selected", "function");
    }
    let source = "---@param arg fun()\nlocal use=function(arg) return arg end";
    expect_reference(source, "arg", "function");
    let source = "---@param arg fun()\nlocal t={f=function(arg) return arg end}";
    expect_reference(source, "arg", "parameter");
}

#[test]
fn only_a_variadic_tail_repeats_the_last_annotated_result() {
    for declaration in [
        "---@return integer, fun() ...\nlocal function make() end",
        "---@type fun(): (n: integer, ...: fun())\nlocal make",
    ] {
        let source = format!("{declaration}\nlocal n,a,b=make()\nreturn n,a,b");
        expect_reference(&source, "n", "variable");
        expect_reference(&source, "a", "function");
        expect_reference(&source, "b", "function");
    }
    for (returns, role) in [("...: fun()", "function"), ("fun()", "variable")] {
        let source = format!("---@type fun(): {returns}\nlocal make\nlocal a,b=make()\nreturn a,b");
        expect_reference(&source, "a", "function");
        expect_reference(&source, "b", role);
    }
}

#[test]
fn annotated_keys_preserve_index_domains_and_literal_identity() {
    for (annotation, hit, miss) in [
        ("---@type [integer, fun()]", "[2]", "[1]"),
        ("---@type table<string, fun()>", ".run", "[1]"),
        ("---@type { [integer]: fun() }", "[1]", "['1']"),
        ("---@class T\n---@field [string] fun()", ".run", "[1]"),
        ("---@class T\n---@field ['run'] fun()", ".run", ".other"),
        ("---@class T\n---@field [1] fun()", "[1]", "['1']"),
        ("---@type { ['x'|'y']: integer, run: fun() }", ".run", ".x"),
    ] {
        let source = format!("{annotation}\nlocal t\nlocal yes,no=t{hit},t{miss}\nreturn yes,no");
        expect_reference(&source, "yes", "function");
        expect_reference(&source, "no", "variable");
    }
}

#[test]
fn deferred_member_resolution_keeps_aliases_and_iteration() {
    for source in [
        "local lib = _G.math; local selected = lib.sin; return selected",
        r#"local selected=string["\098yte"]; return selected"#,
        "for _,selected in pairs(table) do return selected end",
        "local a,b={},{}; a.b=b; b.a=a; local selected=a.b.a.fn; a.fn=print; return selected",
        "local t={}; local function make() return t end; local selected=make().cb; t.cb=print; return selected",
        "local selected = load(''); return selected",
    ] {
        expect_reference(source, "selected", "function");
    }
    for source in [
        "local selected=math.no_such_member; return selected",
        "local math={}; local selected=math.sin; return selected",
        "local selected=table.sin; return selected",
    ] {
        expect_reference(source, "selected", "variable");
    }
}

#[test]
fn borrowed_bindings_restore_each_shadow_and_keep_captured_values() {
    for source in [
        "local f = print; do local f = 1; local f = false end; local selected = f",
        "local f = print; local g = function() return f end; local f = 2; local selected = g()",
        "local g = _G; local print = 1; local selected = g.print",
        "local _G = _G; local selected = _G.math.sin",
        "local _G = _G; for _, v in pairs(_G) do local selected = v end",
        "local load = 1; local selected = _G.load()",
    ] {
        expect_reference(source, "selected", "function");
    }
    for source in [
        "local _G = {}; local selected = _G.print",
        "local f = 0; do local f = print; local f = print end; local selected = f",
        "local f = 0; local g = function() return f end; local f = print; local selected = g()",
    ] {
        expect_reference(source, "selected", "variable");
    }
}

#[test]
fn whitespace_does_not_hide_a_computed_key() {
    for key in ["k", "k()+1", "1", "'key'"] {
        let project = |padding: &str| {
            let source =
                format!("local t = {{[{padding}{key}] = print}}; local f = t.key; return f, t[1]");
            let tokens = Lua::default().collect_semantic_tokens(&source).unwrap();
            tokens
                .into_iter()
                .map(|t| (span_text(&source, t.range).to_owned(), t.kind, t.modifiers))
                .collect::<Vec<_>>()
        };
        assert_eq!(project(" "), project(""));
    }
}
