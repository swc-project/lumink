//! Check raw capture order and semantic export across the language adapters.

use std::fmt::Debug;

use lumink_core::{
    Language, Mode, PositionEncoding, SyntaxMode, TokenStreams, encode_semantic_tokens,
    tokenize_semantic, tokenize_with_syntax,
};

fn assert_syntax_only<L: Language>(language: &mut L, source: &str)
where
    L::Error: Debug,
{
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        let doc = tokenize_with_syntax(language, source, Mode::SyntaxOnly, syntax).unwrap();
        assert_eq!(doc.mode(), Mode::SyntaxOnly);
        assert_eq!(doc.syntax_mode(), Some(syntax));
        assert!(doc.semantic_tokens().is_empty());
        assert!(
            encode_semantic_tokens(&doc, PositionEncoding::Utf16)
                .unwrap()
                .is_empty()
        );
        match syntax {
            SyntaxMode::Zed => assert!(!doc.captures().unwrap().is_empty()),
            SyntaxMode::Vscode => assert!(doc.vscode_syntax().unwrap().runs().len() > 0),
        }
    }
}

fn assert_semantic_export<L: Language>(mut language: L, source: &str)
where
    L::Error: Debug,
{
    assert_syntax_only(&mut language, source);
    let semantic = tokenize_semantic(&mut language, source).unwrap();
    assert_eq!(semantic.source(), source);
    assert_eq!(semantic.mode(), Mode::SemanticOnly);
    assert_eq!(semantic.syntax_mode(), None);
    assert!(semantic.captures().is_none());
    assert!(semantic.vscode_syntax().is_none());
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        let combined = tokenize_with_syntax(&mut language, source, Mode::Combined, syntax).unwrap();
        let id = semantic.metadata().language;
        assert!(std::ptr::eq(semantic.metadata(), combined.metadata()));
        assert_eq!(
            semantic.semantic_tokens(),
            combined.semantic_tokens(),
            "{id}: {syntax:?} changed the semantic stream"
        );
        for encoding in [
            PositionEncoding::Utf8,
            PositionEncoding::Utf16,
            PositionEncoding::Utf32,
        ] {
            assert_eq!(
                encode_semantic_tokens(&semantic, encoding).unwrap(),
                encode_semantic_tokens(&combined, encoding).unwrap(),
                "{id}: {syntax:?} changed {encoding:?} export"
            );
        }
    }
}

#[test]
fn python_semantic_export_is_independent_of_coloring() {
    assert_semantic_export(
        lumink_language_python::Python,
        "def 名称(值: str) -> str:\r\n    return 值\r\n名称(\"😀\")\r\n",
    );
}

#[test]
fn lua_semantic_export_is_independent_of_coloring_for_each_dialect() {
    use lumink_language_lua::{Lua, LuaVersion};
    for version in [
        LuaVersion::Lua51,
        LuaVersion::Lua52,
        LuaVersion::Lua53,
        LuaVersion::Lua54,
        LuaVersion::LuaJit,
    ] {
        assert_semantic_export(
            Lua::new(version),
            "local function greet(value) return value end\r\nlocal output = greet(\"😀\")\r\n",
        );
    }
}

#[test]
fn go_semantic_export_is_independent_of_coloring() {
    assert_semantic_export(
        lumink_language_go::Go,
        "package sample\r\nfunc echo(值 string) string { return 值 }\r\nvar result = echo(\"😀\")\r\n",
    );
}

#[test]
fn toml_semantic_export_is_independent_of_coloring() {
    assert_semantic_export(
        lumink_language_toml::Toml,
        "title = \"😀\"\r\n[server]\r\nport = 80\r\n",
    );
}

#[test]
fn rust_semantic_export_is_independent_of_coloring() {
    assert_semantic_export(
        lumink_language_rust::Rust,
        "fn greet(值: &str) -> &str { 值 }\r\nfn main() { let value = greet(\"😀\"); }\r\n",
    );
}

#[test]
fn typescript_semantic_export_is_independent_of_coloring() {
    assert_semantic_export(
        lumink_language_typescript::TypeScript::default(),
        "function 名称(值: string) { return 值; }\r\n名称(\"😀\");\r\n",
    );
}

#[test]
fn yaml_semantic_export_remains_empty_in_both_syntax_modes() {
    assert_semantic_export(
        lumink_language_yaml::Yaml,
        "名称: 😀\r\nserver:\r\n  ports: [80, 443]\r\n",
    );
}

#[test]
fn markdown_semantic_export_remains_empty_in_both_syntax_modes() {
    assert_semantic_export(
        lumink_language_markdown::Markdown,
        "# 😀\r\n\r\n```typescript\r\nconst value = 1;\r\n```\r\n",
    );
}

#[test]
fn php_semantic_export_remains_empty_in_both_syntax_modes() {
    assert_semantic_export(
        lumink_language_php::Php,
        "<main><?php echo 'café😀'; ?></main>\r\n",
    );
}

#[test]
fn syntax_only_covers_graphql_json_and_script_variants() {
    use lumink_language_json::{Json, Jsonc};
    use lumink_language_typescript::{JavaScript, Jsx, Tsx};

    assert_syntax_only(
        &mut lumink_language_graphql::Graphql,
        "query { user { id } }",
    );
    assert_syntax_only(&mut JavaScript::default(), "const name = undefined;");
    assert_syntax_only(&mut Tsx::default(), "const el = <Box>{name}</Box>;");
    assert_syntax_only(&mut Jsx::default(), "const el = <Box>{name}</Box>;");
    assert_syntax_only(&mut Json, r#"{"name":"示例"}"#);
    assert_syntax_only(&mut Jsonc, "// 😀\r\n{\"name\":true,}");
}

#[test]
fn zed_collectors_interleave_enclosing_and_lexical_captures_in_source_order() {
    fn check<L: Language>(mut language: L, source: &str, text: &str, expected: &[&str])
    where
        L::Error: Debug,
    {
        let metadata = language.metadata();
        for mode in [Mode::SyntaxOnly, Mode::Combined] {
            if !metadata.modes.contains(&mode) {
                continue;
            }
            let TokenStreams::Zed { captures, .. } = language.collect_tokens(source, mode).unwrap()
            else {
                panic!("expected Zed captures");
            };
            assert!(
                captures.is_sorted_by_key(|c| (c.range.start, std::cmp::Reverse(c.range.end))),
                "{} {mode:?}: {captures:?}",
                metadata.language
            );
            // Check precedence and multiplicity at a shared range, too.
            let start = source.find(text).unwrap() as u32;
            let range = (start..start + text.len() as u32).into();
            let names: Vec<_> = captures
                .iter()
                .filter(|c| c.range == range)
                .map(|c| metadata.capture_names[c.kind.0 as usize])
                .collect();
            assert_eq!(names, expected, "{} {mode:?}: {text}", metadata.language);
        }
    }

    check(
        lumink_language_lua::Lua::default(),
        "x=1\n---@type X\n--- b\ny=2",
        "X",
        &["variable", "type"],
    );
    check(
        lumink_language_markdown::Markdown,
        "> [*a*](b)\n> z\n",
        "*a*",
        &["link_text.markup", "emphasis.markup"],
    );
    check(
        lumink_language_markdown::Markdown,
        "| [**a**](b) | c |\n| --- | --- |\n| d | e |\n",
        "**a**",
        &["link_text.markup", "emphasis.strong.markup"],
    );
    check(
        lumink_language_php::Php,
        r#"<?php ( int )$this->a("x")->b;"#,
        r#""x""#,
        &["string", "string"],
    );
    check(
        lumink_language_python::Python,
        r#"f"{x}" is not None"#,
        "{",
        &["punctuation.bracket", "punctuation.special"],
    );
    check(
        lumink_language_typescript::Tsx::default(),
        "<x:a b={<T/>}/>",
        "b",
        &["property", "attribute.jsx"],
    );
    check(
        lumink_language_json::Json,
        r#"{"a\"b":1}"#,
        r#""a\"b""#,
        &["property.json_key"],
    );
    check(
        lumink_language_json::Jsonc,
        r#"{"a":/*x*/"\n"}"#,
        r#""a""#,
        &["string", "property.json_key"],
    );
}
