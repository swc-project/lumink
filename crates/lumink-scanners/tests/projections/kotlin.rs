use super::{captures, stacks};
use lumink_scanners::kotlin::Kotlin;

const ROOT: &str = "source.kotlin";
const STRING: &str = "string.quoted.double.kotlin";
const EXPRESSION: &str = "meta.template.expression.kotlin";

#[test]
fn extension_declarations_and_member_calls_keep_all_overlapping_captures() {
    let source = r#"fun String.`say hi`(n: Int) = "$this: ${n.inc()}""#;
    assert_eq!(
        captures(Kotlin, source),
        [
            ("fun", "keyword.function"),
            ("String", "type"),
            ("String", "type.builtin"),
            (".", "punctuation.delimiter"),
            ("`say hi`", "variable"),
            ("`say hi`", "function"),
            ("(", "punctuation.bracket"),
            ("n", "variable"),
            ("n", "parameter"),
            (":", "punctuation.delimiter"),
            ("Int", "type"),
            ("Int", "type.builtin"),
            (")", "punctuation.bracket"),
            ("=", "operator"),
            (r#""$this: ${n.inc()}""#, "string"),
            ("$", "punctuation.special"),
            ("this", "none"),
            ("${", "punctuation.special"),
            ("n.inc()", "none"),
            ("n", "variable"),
            (".", "punctuation.delimiter"),
            ("inc", "variable"),
            ("inc", "property"),
            ("inc", "function"),
            ("(", "punctuation.bracket"),
            (")", "punctuation.bracket"),
            ("}", "punctuation.special"),
        ]
    );

    assert_eq!(
        stacks(Kotlin, source),
        [
            ("fun", vec![ROOT, "keyword.hard.fun.kotlin"]),
            (" ", vec![ROOT]),
            (
                "String",
                vec![ROOT, "entity.name.type.class.extension.kotlin"]
            ),
            (".", vec![ROOT]),
            (
                "`say hi`",
                vec![ROOT, "entity.name.function.declaration.kotlin"]
            ),
            ("(n: ", vec![ROOT]),
            ("Int", vec![ROOT, "entity.name.type.kotlin"]),
            (") ", vec![ROOT]),
            ("=", vec![ROOT, "keyword.operator.assignment.kotlin"]),
            (" ", vec![ROOT]),
            ("\"", vec![ROOT, STRING]),
            ("$this", vec![ROOT, STRING, "variable.string-escape.kotlin"]),
            (": ", vec![ROOT, STRING]),
            (
                "${",
                vec![
                    ROOT,
                    STRING,
                    EXPRESSION,
                    "punctuation.definition.template-expression.begin"
                ]
            ),
            ("n.", vec![ROOT, STRING, EXPRESSION]),
            (
                "inc",
                vec![ROOT, STRING, EXPRESSION, "entity.name.function.call.kotlin"]
            ),
            ("()", vec![ROOT, STRING, EXPRESSION]),
            (
                "}",
                vec![
                    ROOT,
                    STRING,
                    EXPRESSION,
                    "punctuation.definition.template-expression.end"
                ]
            ),
            ("\"", vec![ROOT, STRING]),
        ]
    );
}

#[test]
fn constructor_and_return_ranges_enclose_their_children() {
    let source = "@JvmInline\ndata class User(val name: String) {\n    fun hello() { return \"Hi, $name\" }\n}\n";
    let spans = captures(Kotlin, source);
    assert_eq!(
        &spans[..8],
        [
            ("@", "attribute"),
            ("JvmInline", "type"),
            ("JvmInline", "attribute"),
            ("data", "keyword"),
            ("class", "keyword"),
            ("User", "type"),
            ("(val name: String)", "constructor"),
            ("(", "punctuation.bracket"),
        ]
    );
    assert!(spans.contains(&("name", "property")));
    assert!(spans.windows(2).any(|items| items
        == [
            ("return \"Hi, $name\"", "keyword.return"),
            ("\"Hi, $name\"", "string"),
        ]));
    assert!(
        captures(Kotlin, "class A private constructor(val a: Int)")
            .contains(&("private constructor(val a: Int)", "constructor"))
    );
    let runs = stacks(Kotlin, source);
    assert!(runs.contains(&(
        "@JvmInline",
        vec![ROOT, "entity.name.type.annotation.kotlin"]
    )));
    assert!(runs.contains(&("User", vec![ROOT, "entity.name.type.class.kotlin"])));
    assert!(runs.contains(&("return", vec![ROOT, "keyword.control.kotlin"])));
}

#[test]
fn annotations_stop_before_their_arguments_and_the_following_declaration() {
    // fwcd's use-site rule can consume the entire line, including the
    // argument string and the declaration after the annotation.
    let source = "@file:JvmName(\"Demo\")\r\n@get:JvmStatic val data = 1";
    let spans = captures(Kotlin, source);
    assert!(spans.contains(&("file", "attribute")));
    assert!(spans.contains(&("get:", "attribute")));
    assert!(spans.contains(&("JvmName", "constructor")));
    assert!(spans.contains(&("data", "variable")));
    let runs = stacks(Kotlin, source);
    assert!(runs.contains(&(
        "@file",
        vec![ROOT, "entity.name.type.annotation-site.kotlin"]
    )));
    assert!(runs.contains(&("\"Demo\"", vec![ROOT, STRING])));
    assert!(runs.contains(&("val", vec![ROOT, "keyword.hard.kotlin"])));
}

#[test]
fn package_import_and_documentation_keep_their_scope_parents() {
    let source = "package app.core\nimport foo.Bar as Baz\n/** @param x sample */\nfun <T> echo(x: T) = println(x)";
    let spans = captures(Kotlin, source);
    assert_eq!(spans[0], ("package app.core", "namespace"));
    assert!(spans.contains(&("import", "include")));
    assert!(spans.contains(&("/** @param x sample */", "comment.doc")));
    assert!(spans.contains(&("println", "function.builtin")));
    let runs = stacks(Kotlin, source);
    assert!(runs.contains(&(
        "app.core",
        vec![ROOT, "meta.package.kotlin", "entity.name.package.kotlin"]
    )));
    assert!(runs.contains(&(
        "as",
        vec![
            ROOT,
            "meta.import.kotlin",
            "entity.name.package.kotlin",
            "keyword.hard.kotlin"
        ]
    )));
    assert!(runs.contains(&(
        "x",
        vec![
            ROOT,
            "comment.block.javadoc.kotlin",
            "variable.parameter.kotlin"
        ]
    )));
}

#[test]
fn raw_strings_escape_nothing_and_multi_dollar_templates_respect_their_arity() {
    let source = r#""""\n \$who ${ items.map { "$it" } }""" "#;
    let spans = captures(Kotlin, source);
    assert!(spans.contains(&("who", "none")));
    assert!(spans.contains(&(r#"items.map { "$it" }"#, "none")));
    let runs = stacks(Kotlin, source);
    assert!(runs.contains(&(
        "$it",
        vec![
            ROOT,
            STRING,
            EXPRESSION,
            STRING,
            "variable.string-escape.kotlin"
        ]
    )));
    assert!(
        !runs
            .iter()
            .any(|(_, path)| path.contains(&"constant.character.escape.kotlin"))
    );

    let source = r#"$$"""$x $$name $${n+1}""""#;
    let templates: Vec<_> = captures(Kotlin, source)
        .into_iter()
        .filter(|(_, kind)| *kind == "none")
        .collect();
    assert_eq!(templates, [("name", "none"), ("n+1", "none")]);
    assert!(stacks(Kotlin, source).contains(&(
        "$$name",
        vec![ROOT, STRING, "variable.string-escape.kotlin"]
    )));
}

#[test]
fn scripts_keep_shebangs_gradle_calls_and_literal_boundaries() {
    let source = "#!/usr/bin/env kotlin\r\nplugins { kotlin(\"jvm\") }\ntasks.register<Test>(\"unit\")\nval pairs = 1..5\nval msg = '\\n'\nval data = listOf(0xFFuL, 0b10, 1.2e-3f)";
    let spans = captures(Kotlin, source);
    for expected in [
        ("#!/usr/bin/env kotlin", "comment"),
        ("plugins", "function"),
        ("register", "function"),
        ("Test", "type"),
        ("..", "operator"),
        ("\\n", "string.escape"),
        ("0xFFuL", "number"),
        ("0xFF", "number"),
        ("1.2e-3f", "float"),
    ] {
        assert!(spans.contains(&expected), "{expected:?}");
    }
    let runs = stacks(Kotlin, source);
    assert!(runs.contains(&("0xFFuL", vec![ROOT, "constant.numeric.hex.kotlin"])));
    assert!(runs.contains(&("0b10", vec![ROOT, "constant.numeric.binary.kotlin"])));
    assert!(runs.contains(&("1.2e-3f", vec![ROOT, "constant.numeric.decimal.kotlin"])));
}

#[test]
fn contextual_names_accessors_and_regular_expressions_stay_distinct() {
    let source = r#"class Config {
    var open: Boolean = true
        get() = field
        set(next) { field = next }
}
val data = Regex("a+")
val marker = "b".toRegex()"#;
    let spans = captures(Kotlin, source);
    for expected in [
        ("open", "property"),
        ("get", "function.builtin"),
        ("set", "function.builtin"),
        ("next", "parameter"),
        ("field", "variable.builtin"),
        ("data", "variable"),
        ("\"a+\"", "string.regex"),
        ("\"b\"", "string.regex"),
    ] {
        assert!(spans.contains(&expected), "{expected:?}");
    }
    let runs = stacks(Kotlin, source);
    assert!(runs.contains(&("set", vec![ROOT, "storage.modifier.other.kotlin"])));
    assert!(!runs.iter().any(|(text, stack)| {
        matches!(*text, "open" | "data") && stack.contains(&"storage.modifier.other.kotlin")
    }));
}

#[test]
fn nested_comments_and_truncated_scopes_recover_on_utf8_boundaries() {
    let source = "/* 外 /* 内 */ 末 */ val 文 = \"👋\r\nfun ok() = 1";
    let spans = captures(Kotlin, source);
    assert_eq!(spans[0], ("/* 外 /* 内 */ 末 */", "comment"));
    assert!(spans.contains(&("文", "variable")));
    assert!(spans.contains(&("\"👋", "string")));
    assert!(spans.contains(&("ok", "function")));

    for source in [
        "class A private constructor(val 名: String = \"${map { \"$it\" }",
        "class F<T, var return>",
        r#"fun f() { return """${ return "😀${  "#,
        "`unterminated\r\n/* unfinished",
    ] {
        for end in source.char_indices().map(|(i, _)| i).chain([source.len()]) {
            let part = &source[..end];
            captures(Kotlin, part);
            let mut offset = 0;
            for (text, stack) in stacks(Kotlin, part) {
                assert_eq!(stack[0], ROOT);
                offset += text.len();
            }
            assert_eq!(offset, part.replace(['\r', '\n'], "").len());
        }
    }
}
