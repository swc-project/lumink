//! Exercise the default dialect through both public syntax projections.

use lumink_core::{Language, Mode, SyntaxMode, tokenize_with_syntax};
use lumink_language_lua::{Lua, LuaVersion};
use lumink_parser_lua::span_text;

const DECLARATION: u32 = 1;
const READONLY: u32 = 1 << 2;
const LIBRARY: u32 = 1 << 9;
const GLOBAL: u32 = 1 << 10;

fn names(mut lua: Lua, source: &str) -> Vec<(&str, &'static str, u32)> {
    let legend = &lua.metadata().legend;
    lua.collect_semantic_tokens(source)
        .unwrap()
        .into_iter()
        .map(|t| {
            (
                span_text(source, t.range),
                legend.token_types[t.kind.0 as usize],
                t.modifiers,
            )
        })
        .collect()
}

#[test]
fn default_projects_global_functions_and_named_varargs() {
    let source = "global function run(...args) return run, args.n end";
    let mut lua = Lua::default();
    let semantic = lua.collect_semantic_tokens(source).unwrap();
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        for mode in [Mode::SyntaxOnly, Mode::Combined] {
            let doc = tokenize_with_syntax(&mut lua, source, mode, syntax).unwrap();
            if mode == Mode::Combined {
                assert_eq!(doc.semantic_tokens(), semantic);
            } else {
                assert!(doc.semantic_tokens().is_empty());
            }
            for (text, capture, scope) in [
                ("global", "keyword", "keyword.global.lua"),
                ("run", "function.definition", "entity.name.function.lua"),
                ("args", "parameter", "variable.parameter.function.lua"),
            ] {
                let start = source.find(text).unwrap() as u32;
                let matches = match syntax {
                    SyntaxMode::Zed => doc.captures().unwrap().iter().any(|c| {
                        c.range.start == start
                            && span_text(source, c.range) == text
                            && doc.metadata().capture_names[c.kind.0 as usize] == capture
                    }),
                    SyntaxMode::Vscode => doc.vscode_syntax().unwrap().runs().any(|(r, stack)| {
                        r.start == start && span_text(source, r) == text && stack.contains(scope)
                    }),
                };
                assert!(matches, "{mode:?} {syntax:?} {text}");
            }
        }
    }
    assert_eq!(
        names(lua, source),
        [
            ("run", "function", GLOBAL | DECLARATION),
            ("args", "parameter", DECLARATION),
            ("run", "function", GLOBAL),
            ("args", "parameter", 0),
            ("n", "property", 0),
        ]
    );
}

#[test]
fn scoped_globals_read_the_old_binding_and_restore_it_on_exit() {
    let source = r#"
local x = print
do
    global <const> *
    local <const> a, b = x, 1
    global x<const> = x
    global function get() return x, a, b, other end
end
return x, get, other
"#;
    assert_eq!(
        names(Lua::default(), source),
        [
            ("x", "function", DECLARATION),
            ("print", "function", LIBRARY),
            ("a", "function", DECLARATION | READONLY),
            ("b", "variable", READONLY),
            ("x", "function", 0),
            ("x", "function", DECLARATION | READONLY | GLOBAL),
            ("x", "function", 0),
            ("get", "function", GLOBAL | DECLARATION),
            ("x", "function", GLOBAL | READONLY),
            ("a", "function", READONLY),
            ("b", "variable", READONLY),
            ("other", "variable", GLOBAL | READONLY),
            ("x", "function", 0),
            ("get", "function", GLOBAL),
            ("other", "variable", GLOBAL),
        ]
    );
}

#[test]
fn only_lua_55_marks_control_variables_readonly_and_knows_table_create() {
    let source = "for i=1,2 do f(i) end; for k,v in iter do f(k,v) end; return table.create";
    for version in LuaVersion::ALL {
        let latest = version == LuaVersion::Lua55;
        let result = names(Lua::new(version), source);
        for control in ["i", "k", "v"] {
            let modifiers: Vec<_> = result
                .iter()
                .filter(|t| t.0 == control)
                .map(|t| t.2)
                .collect();
            let expected = if latest && control != "v" {
                [READONLY, READONLY]
            } else {
                [DECLARATION, 0]
            };
            assert_eq!(modifiers, expected, "{version:?} {control}");
        }
        let member = if latest { "method" } else { "property" };
        assert_eq!(result.last(), Some(&("create", member, 0)), "{version:?}");
    }
}

#[test]
fn incomplete_global_declarations_do_not_hide_a_local() {
    for broken in [
        "global x =",
        "global x,",
        "global <const",
        "global function x(",
    ] {
        let source = format!("local x = print\n{broken}\nlocal kept = x\nreturn kept");
        let result = names(Lua::default(), &source);
        assert!(
            result.ends_with(&[
                ("kept", "function", DECLARATION),
                ("x", "function", 0),
                ("kept", "function", 0),
            ]),
            "{broken}: {result:?}"
        );
    }
}
