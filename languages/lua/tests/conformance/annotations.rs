use lumink_core::{Language, Mode, SemanticToken, SyntaxMode, TokenStreams, tokenize_with_syntax};
use lumink_language_lua::{Lua, LuaVersion};
use lumink_parser_lua::span_text;

use super::support::{check_modes, disjoint};

#[test]
fn compact_annotation_markers_end_before_the_next_token() {
    let source =
        "---@class(partial) Foo\n---@alias Event\n---|'BufAdd'\n---|>\"名 前\"\n---|+'Open'";
    let mut lua = Lua::default();
    let tokens = lua.collect_semantic_tokens(source).unwrap();
    disjoint(source, tokens.iter().map(|t| t.range));
    let parts: Vec<_> = tokens
        .iter()
        .filter(|t| lua.metadata().legend.token_types[t.kind.0 as usize] != "comment")
        .map(|t| span_text(source, t.range))
        .collect();
    assert_eq!(
        parts,
        [
            "@class",
            "(partial)",
            "Foo",
            "@alias",
            "Event",
            "|",
            "'BufAdd'",
            "|>",
            "\"名 前\"",
            "|+",
            "'Open'"
        ]
    );
    check_modes("document", source, LuaVersion::default());
}

#[test]
fn annotations_keep_context_across_lines_but_not_groups() {
    for source in [
        "---@param a T\n---@generic const T\n---@return T\nlocal function run(a) return a end\n---@type T\nlocal b",
        "---@alias F<T> { [K in keyof T]: T[K]|nil }\n---@class L: integer[]\n---@field [string] F<L>\nlocal L={}",
        "---@alias Tree\n---| string # a leaf\n--- a branch\n---| Tree[]\n---@type Tree\nlocal t",
        "---@language sql\nlocal q=[[SELECT 1]]\nlocal a=q --[==[@as string?]==]",
        "---@return fun(): (x: number, y: number)\nlocal function f() end",
    ] {
        check_modes(source, source, LuaVersion::Lua54);
    }
}

#[test]
fn a_continued_type_ends_before_trailing_spaces_in_both_vocabularies() {
    let source = "---@alias Result\r\n---| string\r\n---| number  \r\nlocal value";
    let end = source.find("  \r\n").unwrap() as u32;
    let mut lua = Lua::default();
    for mode in [Mode::SyntaxOnly, Mode::Combined] {
        let zed = lua.collect_tokens(source, mode).unwrap();
        let TokenStreams::Zed { captures, .. } = zed else {
            unreachable!()
        };
        let comment = captures
            .iter()
            .rfind(|capture| lua.metadata().capture_names[capture.kind.0 as usize] == "comment")
            .unwrap();
        assert_eq!(comment.range.end, end);
        let vs = lua.collect_vscode_tokens(source, mode).unwrap().unwrap();
        let TokenStreams::Vscode { syntax, .. } = vs else {
            unreachable!()
        };
        let last = syntax
            .runs()
            .filter(|(_, scopes)| scopes.contains("comment.line.double-dash.documentation.lua"))
            .last()
            .unwrap();
        assert_eq!(last.0.end, end);
    }
}

#[test]
fn comment_runs_preserve_inline_owners_lookahead_and_eof() {
    for source in [
        "local x = '---@type fun()' -- @type fun()\nreturn x",
        "return [=[---| string\n--[[@as fun()]]]=] -- plain",
        "local cb ---@type fun()\n---@type string\nlocal s\nreturn cb,s",
        "local x = f --[[one]] -- second\n ?. --[[three]] (x)",
        "local --[[one]] -- two\n function f(a) ---@param x T  \nreturn a end",
        "---@alias A\n---| string \n\n---| number  \n--[==[@as A]==]",
        "--[[@as T]]\n--- @class 名\n---@field 字段 fun()\nlocal 名={}",
        "local t = { name ---@type fun()\n = print }\n--- @alias F\n---| fun()  ",
    ] {
        for version in LuaVersion::ALL {
            check_modes(source, source, version);
        }
    }
}

#[test]
fn invalid_annotation_recovers_the_next_tag_and_binding() {
    for prefix in [
        "(".repeat(10_000),
        "table<string, ".repeat(10_000),
        "{ open: fun(x: ".to_owned(),
    ] {
        let source =
            format!("---@alias Incomplete {prefix}\n---@type fun()\nlocal kept\nreturn kept");
        check_modes("document", &source, LuaVersion::default());
        let semantic = Lua::default().collect_semantic_tokens(&source).unwrap();
        let token = semantic.last().unwrap();
        assert_eq!(span_text(&source, token.range), "kept");
        assert_eq!(
            Lua::default().metadata().legend.token_types[token.kind.0 as usize],
            "function"
        );
    }
}

#[test]
fn luacats_lexical_roles_are_available_without_semantic_analysis() {
    let source = concat!(
        "---@private\n---@protected\n---@package\n---@vararg string\n",
        "---@enum (key) Flag\n---@param opt? T\n---@field value? string\n",
        "---@param ... fun()\n---@cast x +boolean, -number\n",
        "---@alias Mode\n---| 'auto'\n---| 'manual'\nlocal x",
    );
    let [zed, vscode] = check_modes("luacats", source, LuaVersion::default());
    let zed_at = |text: &str, offset: u32| {
        let start = source.find(text).unwrap() as u32 + offset;
        let capture = zed
            .captures()
            .unwrap()
            .iter()
            .rev()
            .find(|c| c.range.start <= start && start < c.range.end)
            .unwrap();
        zed.metadata().capture_names[capture.kind.0 as usize]
    };
    assert_eq!(zed_at("...", 0), "variable.parameter");
    assert_eq!(zed_at("opt?", 3), "variable.parameter");
    assert_eq!(zed_at("value?", 5), "variable.member");
    assert_eq!(zed_at("key", 0), "keyword.modifier");
    assert_eq!(zed_at("string", 0), "string.documentation");
    let syntax = vscode.vscode_syntax().unwrap();
    for (text, scope) in [
        ("@private", "storage.type.annotation.lua"),
        ("@protected", "storage.type.annotation.lua"),
        ("@package", "storage.type.annotation.lua"),
        ("@vararg", "storage.type.annotation.lua"),
        ("| ", "storage.type.annotation.lua"),
        ("auto", "string.quoted.single.lua"),
        ("+boolean", "keyword.operator.lua"),
        ("-number", "keyword.operator.lua"),
    ] {
        let offset = source.find(text).unwrap() as u32;
        assert!(
            syntax
                .runs()
                .any(|(r, s)| r.start <= offset && offset < r.end && s.contains(scope)),
            "{text}"
        );
    }
}

#[test]
fn alias_alternatives_survive_prose_and_an_initial_type() {
    for base in ["", " string"] {
        let source = format!(
            "---@alias Handler{base}\n---\n--- No callback\n---| 'skip'\n\
             --- Otherwise call it\n---|+ fun()\n---@type Handler\nlocal cb\nreturn cb"
        );
        let [doc, _] = check_modes("variants", &source, LuaVersion::default());
        let role = |text: &str| {
            let token = doc
                .semantic_tokens()
                .iter()
                .rev()
                .find(|token| span_text(&source, token.range) == text)
                .unwrap();
            doc.metadata().legend.token_types[token.kind.0 as usize]
        };
        assert_eq!(role("'skip'"), "string");
        assert_eq!(role("|+"), "keyword");
        assert_eq!(role("cb"), "function");
    }
}

#[test]
fn annotation_tokens_split_descriptions_types_and_continuation_comments() {
    let source = concat!(
        "---@generic T\n---@param name prefix.`T`.suffix\n",
        "---@param ... async fun(): (key: string, value: number)\n",
        "---@return string ...\n---@see http.get Fetch data\n",
        "local function f(...) end\n",
        "local x\n---@cast x {\n--- 运行: fun(),\n--- id: integer\n--- }\n",
        "local cb=x.运行 --[=[ @as fun() ]=]\nreturn cb",
    );
    let [doc, _] = check_modes("annotations", source, LuaVersion::default());
    let tokens = doc.semantic_tokens();
    disjoint(source, tokens.iter().map(|t| t.range));
    let legend = &doc.metadata().legend;
    for (text, kind, modifier) in [
        ("prefix.`T`.suffix", "type", Some("modification")),
        ("...", "parameter", None),
        ("async", "keyword", Some("async")),
        ("key", "parameter", None),
        ("value", "parameter", None),
        ("http.get", "class", None),
        ("Fetch data", "comment", None),
        ("运行", "property", Some("declaration")),
        ("@as", "keyword", Some("documentation")),
        ("cb", "function", Some("declaration")),
    ] {
        let offset = source.find(text).unwrap() as u32;
        let token = tokens
            .iter()
            .find(|t| t.range.start == offset)
            .unwrap_or_else(|| panic!("{text}"));
        assert_eq!(span_text(source, token.range), text);
        assert_eq!(legend.token_types[token.kind.0 as usize], kind, "{text}");
        if let Some(modifier) = modifier {
            let bit = legend
                .token_modifiers
                .iter()
                .position(|&m| m == modifier)
                .unwrap();
            assert_ne!(token.modifiers & (1 << bit), 0, "{text}");
        }
    }
    assert_eq!(
        tokens
            .iter()
            .filter(|t| span_text(source, t.range) == "...")
            .count(),
        2
    );
}

#[test]
fn annotation_settings_do_not_change_ordinary_comments_or_string_contents() {
    let source = concat!(
        "-- @type T\n-- café 😀\n--[[---@field v number]]\n",
        "local str = '---@type fun()' -- text\n",
        "local raw = [==[--[[@as number]]]==]\n",
        "return str, raw --[=[ ordinary ]=]",
    );
    for version in LuaVersion::ALL {
        check_plain_comments(version, source, source);
    }
}

fn check_plain_comments(version: LuaVersion, source: &str, ordinary: &str) {
    let mut reference = Lua::new(version);
    let mut plain = reference.with_annotations(false);
    for mode in [Mode::SyntaxOnly, Mode::Combined, Mode::SemanticOnly] {
        for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
            let actual = tokenize_with_syntax(&mut plain, source, mode, syntax).unwrap();
            let expected = tokenize_with_syntax(&mut reference, ordinary, mode, syntax).unwrap();
            assert_eq!(actual.captures(), expected.captures());
            assert_eq!(actual.semantic_tokens(), expected.semantic_tokens());
            if let Some(vs) = actual.vscode_syntax() {
                assert!(vs.runs().eq(expected.vscode_syntax().unwrap().runs()));
            }
        }
    }
}

#[test]
fn disabling_annotations_treats_every_doc_group_as_ordinary_comments() {
    let source = concat!(
        "---@class Thing\r\n---@field callback fun()\r\nlocal Thing = {}\r\n",
        "--- @alias 名 string\n---| '你好'  \n--- prose\n",
        "---@type fun()\t\nlocal cb\n",
        "local inline ---@type fun()\n",
        "local value = Thing --[==[@as Thing]==]\n",
        "--[[@as fun()\nsecond line]]\n",
        "local function run(---@param x string\nx) return x end\n",
        "---@language sql\nlocal sql = [=[SELECT 1]=]\n",
        "local kept = print\nreturn kept, cb",
    );
    // Only mask the comment markers. All offsets and string bytes must survive.
    let ordinary = source.replace("---", "-- ").replace("[@as", "[ as");
    for version in LuaVersion::ALL {
        let mut lua = Lua::new(version).with_annotations(false);
        let mut reference = Lua::new(version);
        let semantic = lua.collect_semantic_tokens(source).unwrap();
        assert_eq!(
            semantic,
            reference.collect_semantic_tokens(&ordinary).unwrap()
        );
        let enabled = lua
            .with_annotations(true)
            .collect_semantic_tokens(source)
            .unwrap();
        assert_eq!(enabled, reference.collect_semantic_tokens(source).unwrap());
        let kind = |t: &SemanticToken| lua.metadata().legend.token_types[t.kind.0 as usize];
        assert_eq!(kind(enabled.last().unwrap()), "function");
        assert_eq!(kind(semantic.last().unwrap()), "variable");
        assert!(
            semantic
                .iter()
                .any(|t| span_text(source, t.range) == "kept" && kind(t) == "function")
        );
        check_plain_comments(version, source, &ordinary);
    }
}
