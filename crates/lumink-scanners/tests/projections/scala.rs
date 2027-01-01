use super::{captures, stacks};
use lumink_scanners::scala::Scala;

fn local_scopes(source: &str) -> Vec<(&str, Vec<&'static str>)> {
    let mut runs = stacks(Scala, source);
    for (_, scopes) in &mut runs {
        assert_eq!(scopes.remove(0), "source.scala");
    }
    runs
}

#[test]
fn method_names_retain_their_declaration_and_call_roles() {
    let source = "def ping(n: Int) = obj.put(n)";
    assert_eq!(
        captures(Scala, source),
        [
            ("def", "keyword.function"),
            ("ping", "function.method"),
            ("ping", "function"),
            ("(", "punctuation.bracket"),
            ("n", "parameter"),
            ("Int", "type"),
            (")", "punctuation.bracket"),
            (".", "punctuation.delimiter"),
            ("put", "function.method"),
            ("put", "property"),
            ("(", "punctuation.bracket"),
            (")", "punctuation.bracket"),
        ]
    );
    let bracket = "meta.bracket.scala";
    assert_eq!(
        local_scopes(source),
        [
            ("def", vec!["keyword.declaration.scala"]),
            (" ", vec![]),
            ("ping", vec!["entity.name.function.declaration"]),
            ("(", vec![bracket]),
            ("n", vec!["variable.parameter.scala"]),
            (":", vec!["meta.colon.scala"]),
            (" ", vec![]),
            ("Int", vec!["entity.name.class"]),
            (")", vec![bracket]),
            (" ", vec![]),
            ("=", vec!["keyword.operator.comparison.scala"]),
            (" obj.put", vec![]),
            ("(", vec![bracket]),
            ("n", vec![]),
            (")", vec![bracket]),
        ]
    );
}

#[test]
fn interpolation_has_one_zed_parent_and_separate_textmate_segments() {
    let source = r#"s"$name:${f(1)}""#;
    assert_eq!(
        captures(Scala, source),
        [
            (source, "string"),
            ("s", "function"),
            ("$", "punctuation.special"),
            ("name", "none"),
            ("$", "punctuation.special"),
            ("{f(1)}", "none"),
            ("{", "punctuation.bracket"),
            ("f", "function"),
            ("(", "punctuation.bracket"),
            ("1", "number"),
            (")", "punctuation.bracket"),
            ("}", "punctuation.bracket"),
        ]
    );
    let string = "string.quoted.double.interpolated.scala";
    let expression = "meta.template.expression.scala";
    let begin = "punctuation.definition.template-expression.begin.scala";
    let embedded = "meta.embedded.line.scala";
    assert_eq!(
        local_scopes(source),
        [
            ("s", vec!["keyword.interpolation.scala"]),
            (
                "\"",
                vec![string, "punctuation.definition.string.begin.scala"]
            ),
            ("$", vec![expression, begin]),
            ("name", vec![expression]),
            (":", vec![string]),
            ("${", vec![expression, begin]),
            ("f", vec![expression, embedded]),
            ("(", vec![expression, embedded, "meta.bracket.scala"]),
            ("1", vec![expression, embedded, "constant.numeric.scala"]),
            (")", vec![expression, embedded, "meta.bracket.scala"]),
            (
                "}",
                vec![
                    expression,
                    "punctuation.definition.template-expression.end.scala"
                ]
            ),
            (
                "\"",
                vec![string, "punctuation.definition.string.end.scala"]
            ),
        ]
    );
}

#[test]
fn raw_multiline_and_nested_interpolators_resume_the_correct_body() {
    let source = "raw\"\"\"\\n$$\r\n${s\"$n\"}$m\"\"\"";
    let zed = captures(Scala, source);
    assert_eq!(zed[0], (source, "string"));
    assert_eq!(
        zed.iter()
            .filter(|(_, name)| *name == "punctuation.special")
            .count(),
        3
    );
    assert!(zed.contains(&("s\"$n\"", "string")));
    let runs = local_scopes(source);
    let expression = "meta.template.expression.scala";
    let embedded = "meta.embedded.line.scala";
    assert!(runs.contains(&("\\n", vec!["string.quoted.triple.interpolated.scala"])));
    assert!(runs.contains(&("$$", vec!["constant.character.escape.interpolation.scala"])));
    assert!(runs.contains(&("n", vec![expression, embedded, expression])));
    assert!(runs.contains(&("m", vec![expression])));
    assert_eq!(captures(Scala, "\"$name\""), [("\"$name\"", "string")]);
    assert!(local_scopes(r#""\123\q""#).contains(&(
        "\\q",
        vec![
            "string.quoted.double.scala",
            "invalid.illegal.unrecognized-string-escape.scala",
        ]
    )));
}

#[test]
fn class_fields_type_parameters_and_contextual_words_use_their_positions() {
    let source = "case class Box[A](val value: A, n: Int)\n\
        enum Color:\n  case Red, Blue\n\
        extension (n: Int)\n  inline def show(using ctx: Ctx) = n.toString\n\
        opaque type Id = Long\n\
        val using = 1\nval n = open(2)";
    let zed = captures(Scala, source);
    for capture in [
        ("value", "property"),
        ("n", "property"),
        ("Color", "enum"),
        ("Red", "type"),
        ("inline", "label"),
        ("using", "keyword"),
        ("ctx", "parameter"),
        ("opaque", "keyword.modifier"),
        ("Id", "type.definition"),
        ("using", "variable"),
        ("open", "function"),
    ] {
        assert!(zed.contains(&capture), "{capture:?}");
    }
    let runs = local_scopes(source);
    assert!(runs.contains(&("Box", vec!["entity.name.class.declaration"])));
    assert!(runs.contains(&("inline", vec!["storage.modifier.other"])));
    assert!(runs.contains(&("using", vec!["keyword.declaration.scala"])));
    assert!(runs.contains(&("using", vec!["variable.stable.declaration.scala"])));
    assert!(runs.contains(&("Id", vec!["entity.name.type.declaration"])));
}

#[test]
fn scala_three_end_markers_keep_the_enclosed_name_out_of_comments() {
    let source = "object Main:\n  val n = 2\nend Main";
    assert_eq!(
        captures(Scala, source).last(),
        Some(&("end Main", "keyword"))
    );
    assert_eq!(
        local_scopes(source).last(),
        Some(&("Main", vec!["entity.name.type.declaration"]))
    );
}

#[test]
fn import_selectors_keep_context_when_a_type_is_renamed() {
    let source = "import a.b.{Foo => Bar, Baz}\nval item = Foo(1)";
    let runs = local_scopes(source);
    let import = "meta.import.scala";
    let selector = "meta.import.selector.scala";
    assert!(runs.contains(&(
        "Foo",
        vec![
            import,
            selector,
            "entity.name.class.import.renamed-from.scala"
        ]
    )));
    assert!(runs.contains(&("=>", vec![import, selector, "keyword.other.arrow.scala"])));
    assert!(runs.contains(&(
        "Bar",
        vec![
            import,
            selector,
            "entity.name.class.import.renamed-to.scala"
        ]
    )));
    assert!(runs.contains(&("Foo", vec!["entity.name.class"])));
    let zed = captures(Scala, source);
    assert!(zed.contains(&("a", "namespace")));
    assert!(zed.contains(&("Foo", "constructor")));
    assert_eq!(zed.iter().filter(|c| **c == ("Baz", "type")).count(), 2);
}

#[test]
fn comments_nest_while_script_directives_expose_their_key_and_value() {
    let source = "#!/usr/bin/env scala\r\n//> using dep \"org::lib:1\"\r\n/* α /* β */ γ */";
    assert_eq!(
        captures(Scala, source),
        [
            ("#!/usr/bin/env scala", "comment"),
            ("//> using dep \"org::lib:1\"", "comment"),
            ("using", "keyword"),
            ("dep", "parameter"),
            (" \"org::lib:1\"", "string"),
            ("/* α /* β */ γ */", "comment"),
        ]
    );
    let runs = local_scopes(source);
    let comment = "comment.block.scala";
    let marker = "punctuation.definition.comment.scala";
    assert!(runs.contains(&(" β ", vec![comment, comment])));
    assert!(runs.contains(&("*/", vec![comment, comment, marker])));
    assert!(runs.contains(&(
        "dep",
        vec!["comment.line.shebang.scala", "entity.name.import.scala"]
    )));
    assert!(runs.contains(&(
        "org::lib:1",
        vec!["comment.line.shebang.scala", "string.quoted.double.scala",]
    )));
    assert!(local_scopes("/** @param x value */").contains(&(
        "x",
        vec![
            "comment.block.documentation.scala",
            "variable.parameter.scala",
        ]
    )));
}

#[test]
fn operators_and_quotes_keep_their_roles_in_scripts_and_staged_code() {
    let source = "project.settings(name := \"demo\")\n\
        def `class`() = '{ val c = '\\n'; ${ helper('c) } }\n\
        val n = -0xFFL; val f = .5e+2d\n\
        @main def run() = x.`match`()";
    let zed = captures(Scala, source);
    assert!(zed.contains(&(":=", "operator")));
    assert!(!zed.contains(&("name", "parameter")));
    assert!(zed.contains(&("`class`", "function.method")));
    assert!(zed.contains(&("`match`", "property")));
    assert!(zed.contains(&("'\\n'", "string")));
    assert!(zed.contains(&("helper", "function")));
    assert!(zed.contains(&("@main", "attribute")));
    assert!(zed.contains(&("-0xFFL", "number")));
    assert!(zed.contains(&(".5e+2d", "number")));
    let runs = local_scopes(source);
    assert!(runs.contains(&("$", vec!["keyword.control.flow.staging.scala"])));
    assert!(runs.contains(&("0xFFL", vec!["constant.numeric.scala"])));
    assert!(runs.contains(&("`class`", vec!["entity.name.function.declaration"])));
    assert!(runs.contains(&("()", vec!["meta.parentheses.scala", "meta.bracket.scala"])));
}

#[test]
fn incomplete_documents_recover_without_losing_unicode_boundaries() {
    let source = "/*注/*文*/ */ def 名字() = s\"${f(\"😀\", s\"$名\")}\"\r\nval foo = '字'";
    for (end, _) in source.char_indices() {
        let prefix = &source[..end];
        captures(Scala, prefix);
        let text = local_scopes(prefix)
            .into_iter()
            .map(|(s, _)| s)
            .collect::<String>();
        assert_eq!(text, prefix.replace(['\r', '\n'], ""));
    }
    let broken = "\"unfinished\r\nval valid = 42";
    assert!(captures(Scala, broken).contains(&("valid", "variable")));
    let deep = "s\"${".repeat(2048);
    captures(Scala, &deep);
    local_scopes(&deep);
}
