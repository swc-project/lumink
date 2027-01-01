use super::{captures, stacks};
use lumink_scanners::csharp::CSharp;

#[test]
fn member_invocation_retains_all_three_captures() {
    let code = "class C { int F(int n) => o.F(n); }";
    assert_eq!(
        captures(CSharp, code),
        [
            ("class", "keyword"),
            ("C", "variable"),
            ("C", "type"),
            ("{", "punctuation.bracket"),
            ("int", "type.builtin"),
            ("F", "variable"),
            ("F", "function"),
            ("(", "punctuation.bracket"),
            ("int", "type.builtin"),
            ("n", "variable"),
            ("n", "variable.parameter"),
            (")", "punctuation.bracket"),
            ("=>", "operator"),
            ("o", "variable"),
            (".", "punctuation.delimiter"),
            ("F", "variable"),
            ("F", "property"),
            ("F", "function"),
            ("(", "punctuation.bracket"),
            ("n", "variable"),
            (")", "punctuation.bracket"),
            (";", "punctuation.delimiter"),
            ("}", "punctuation.bracket"),
        ]
    );
    let names: Vec<_> = stacks(CSharp, code)
        .into_iter()
        .filter(|(s, _)| matches!(*s, "C" | "F" | "n" | "o"))
        .collect();
    assert_eq!(
        names,
        [
            ("C", vec!["source.cs", "entity.name.type.class.cs"]),
            ("F", vec!["source.cs", "entity.name.function.cs"]),
            ("n", vec!["source.cs", "entity.name.variable.parameter.cs"]),
            ("o", vec!["source.cs", "variable.other.object.cs"]),
            ("F", vec!["source.cs", "entity.name.function.cs"]),
            ("n", vec!["source.cs", "variable.other.readwrite.cs"]),
        ]
    );
}

#[test]
fn raw_string_brace_width_and_quote_captures() {
    let code = r####"var s = $$"""x {y} {{n}}""";"####;
    assert_eq!(
        captures(CSharp, code),
        [
            ("var", "keyword"),
            ("s", "variable"),
            ("=", "operator"),
            (&code[8..code.len() - 1], "string"),
            ("$$", "string"),
            ("\"\"\"", "string"),
            ("{{", "punctuation.bracket"),
            ("n", "variable"),
            ("}}", "punctuation.bracket"),
            ("\"\"\"", "string"),
            (";", "punctuation.delimiter"),
        ]
    );
    let root = "source.cs";
    let string = "string.quoted.double.cs";
    let hole = "meta.embedded.interpolation.cs";
    assert_eq!(
        stacks(CSharp, code)
            .into_iter()
            .filter(|(_, scopes)| scopes.get(1) == Some(&string))
            .collect::<Vec<_>>(),
        [
            (
                "$$\"\"\"",
                vec![root, string, "punctuation.definition.string.begin.cs"]
            ),
            ("x {y} ", vec![root, string]),
            (
                "{{",
                vec![
                    root,
                    string,
                    hole,
                    "punctuation.definition.interpolation.begin.cs"
                ]
            ),
            ("n", vec![root, string, hole, "variable.other.readwrite.cs"]),
            (
                "}}",
                vec![
                    root,
                    string,
                    hole,
                    "punctuation.definition.interpolation.end.cs"
                ]
            ),
            (
                "\"\"\"",
                vec![root, string, "punctuation.definition.string.end.cs"]
            ),
        ]
    );
}

#[test]
fn nested_interpolation_and_verbatim_quotes_keep_their_parents() {
    let code = r#"var path = @"a""b"; var n = $"{Foo($@"path {x}")}";"#;
    let result = stacks(CSharp, code);
    assert!(result.contains(&(
        "\"\"",
        vec![
            "source.cs",
            "string.quoted.double.cs",
            "constant.character.escape.cs"
        ]
    )));
    assert!(result.contains(&(
        "x",
        vec![
            "source.cs",
            "string.quoted.double.cs",
            "meta.embedded.interpolation.cs",
            "string.quoted.double.cs",
            "meta.embedded.interpolation.cs",
            "variable.other.readwrite.cs"
        ]
    )));
    let zed = captures(CSharp, code);
    assert!(zed.contains(&(r#"@"a""b""#, "string")));
    assert!(!zed.contains(&("\"\"", "string.escape")));
    // Escaped braces adjacent to a real hole are literal text on each side.
    assert!(captures(CSharp, r#"var x = $"{{{n:D3}}}";"#).contains(&("n", "variable")));
}

#[test]
fn type_and_property_context_survive_nested_delimiters() {
    let code = "class Box<T> { [Required] public T? Name { get; init; } public Box(T item) => Name = item; }";
    let zed = captures(CSharp, code);
    assert!(zed.contains(&("Required", "attribute")));
    assert!(zed.contains(&("Box", "constructor")));
    assert!(zed.contains(&("T", "property.definition")));
    assert!(
        zed.windows(3)
            .any(|names| names == [("T", "variable"), ("T", "type"), ("T", "type")])
    );
    let vs = stacks(CSharp, code);
    assert!(vs.contains(&(
        "Name",
        vec!["source.cs", "entity.name.variable.property.cs"]
    )));
    assert!(vs.contains(&("get", vec!["source.cs", "storage.type.accessor.get.cs"])));
    assert!(vs.contains(&("init", vec!["source.cs", "storage.type.accessor.init.cs"])));
    assert!(vs.contains(&(
        "?",
        vec!["source.cs", "punctuation.separator.question-mark.cs"]
    )));
}

#[test]
fn decimal_exponent_and_radix_suffix_have_separate_roles() {
    let code = "var n = 0xFFuL + 1_234.5e-2m;";
    assert_eq!(
        captures(CSharp, code),
        [
            ("var", "keyword"),
            ("n", "variable"),
            ("=", "operator"),
            ("0xFFuL", "number"),
            ("+", "operator"),
            ("1_234.5e-2m", "number"),
            (";", "punctuation.delimiter"),
        ]
    );
    let vs = stacks(CSharp, code);
    assert!(vs.contains(&(
        "0x",
        vec!["source.cs", "constant.numeric.other.preffix.hex.cs"]
    )));
    assert!(vs.contains(&(
        "_",
        vec![
            "source.cs",
            "constant.numeric.decimal.cs",
            "constant.numeric.other.separator.thousands.cs"
        ]
    )));
    assert!(vs.contains(&("-", vec!["source.cs", "keyword.operator.arithmetic.cs"])));
    assert!(vs.contains(&("m", vec!["source.cs", "constant.numeric.other.suffix.cs"])));
}

#[test]
fn directive_symbols_and_script_paths_use_preprocessor_scopes() {
    let code = "#define DEBUG\r\n#if DEBUG && !TEST\r\n#r \"shared.dll\"\r\n#load \"lib.csx\"\r\n#endif\r\n";
    assert_eq!(
        captures(CSharp, code),
        [
            ("DEBUG", "variable"),
            ("&&", "operator"),
            ("!", "operator"),
            ("TEST", "variable"),
            ("\"shared.dll\"", "string"),
            ("\"lib.csx\"", "string"),
        ]
    );
    let vs = stacks(CSharp, code);
    assert_eq!(
        vs.iter()
            .filter(|(text, scopes)| *text == "DEBUG"
                && scopes
                    == &[
                        "source.cs",
                        "meta.preprocessor.cs",
                        "entity.name.variable.preprocessor.symbol.cs"
                    ])
            .count(),
        2
    );
    assert!(vs.contains(&(
        "load",
        vec![
            "source.cs",
            "meta.preprocessor.cs",
            "keyword.preprocessor.load.cs"
        ]
    )));
    assert!(vs.contains(&(
        "\"lib.csx\"",
        vec![
            "source.cs",
            "meta.preprocessor.cs",
            "string.quoted.double.cs"
        ]
    )));
}

#[test]
fn contextual_words_and_nullable_operators_are_position_sensitive() {
    let code = "var record = @class.get(); var result = list.Select((int x) => x > 0 ? x : 0);";
    let zed = captures(CSharp, code);
    assert!(zed.contains(&("record", "variable")));
    assert!(zed.contains(&("@class", "variable")));
    assert!(zed.contains(&("get", "function")));
    assert!(!zed.contains(&("get", "keyword")));
    assert!(zed.contains(&("x", "variable.parameter")));
    let vs = stacks(CSharp, code);
    assert!(vs.contains(&(
        "?",
        vec!["source.cs", "keyword.operator.conditional.question-mark.cs"]
    )));
    assert!(vs.contains(&(
        ":",
        vec!["source.cs", "keyword.operator.conditional.colon.cs"]
    )));
}

#[test]
fn switch_patterns_end_at_the_arm_arrow() {
    let code = "return key switch { int _ => _ => 0, _ when ready => n => n, _ => fallback };";
    let zed = captures(CSharp, code);
    assert!(zed.contains(&("switch", "keyword")));
    assert!(zed.contains(&("when", "keyword")));
    assert!(zed.contains(&("ready", "variable")));
    assert!(!zed.contains(&("key", "type")));
    assert!(!zed.contains(&("_", "variable")));
    let discard = vec!["source.cs", "variable.language.discard.cs"];
    let param = vec!["source.cs", "entity.name.variable.parameter.cs"];
    let names: Vec<_> = stacks(CSharp, code)
        .into_iter()
        .filter(|(name, _)| matches!(*name, "_" | "n"))
        .collect();
    assert_eq!(
        names,
        [
            ("_", discard.clone()),
            ("_", param.clone()),
            ("_", discard.clone()),
            ("n", param),
            ("n", vec!["source.cs", "variable.other.readwrite.cs"]),
            ("_", discard),
        ]
    );
}

#[test]
fn switch_statements_and_parenthesized_inputs_keep_expression_roles() {
    let code = "switch (x) { default: _ = (x) switch /* arms */ { _ => 1 }; break; }";
    let names: Vec<_> = captures(CSharp, code)
        .into_iter()
        .filter(|(name, _)| matches!(*name, "switch" | "x" | "_"))
        .collect();
    assert_eq!(
        names,
        [
            ("switch", "keyword"),
            ("x", "variable"),
            ("_", "variable"),
            ("x", "variable"),
            ("switch", "keyword"),
        ]
    );
    super::check_prefixes(CSharp, code);
}

#[test]
fn documentation_xml_is_nested_in_one_comment() {
    let code = "  /// <param name=\"x\">你好</param>\r\n";
    assert_eq!(
        captures(CSharp, code),
        [("/// <param name=\"x\">你好</param>", "comment")]
    );
    let vs = stacks(CSharp, code);
    let doc = "comment.block.documentation.cs";
    assert!(vs.contains(&(
        "param",
        vec![
            "source.cs",
            doc,
            "meta.tag.cs",
            "entity.name.tag.cs",
            "entity.name.tag.localname.cs"
        ]
    )));
    assert!(vs.contains(&(
        "x",
        vec!["source.cs", doc, "meta.tag.cs", "string.quoted.double.cs"]
    )));
}

#[test]
fn unfinished_prefixes_and_deep_holes_preserve_valid_ranges() {
    let code = "/// <summary>名😀</summary>\r\nclass C<T> { string P => $\"{F($@\"{x}\")}\"; string S = $$\"\"\"文字{{n}}\"\"\"; /* ... */ }";
    super::check_prefixes(CSharp, code);
    let deep = format!("{}0{}", "$\"{".repeat(1024), "}\"".repeat(1024));
    captures(CSharp, &deep);
    stacks(CSharp, &deep);
    let unfinished = "string s = \"cut\\\r\nvar ok = 1;";
    assert!(captures(CSharp, unfinished).contains(&("ok", "variable")));
}

#[test]
fn extension_receiver_and_checked_expression_depend_on_location() {
    let code = "class C { static int Add(this int x, in int y) => checked(x+y); }";
    let vs = stacks(CSharp, code);
    assert!(vs.contains(&("this", vec!["source.cs", "storage.modifier.this.cs"])));
    assert!(vs.contains(&("in", vec!["source.cs", "storage.modifier.in.cs"])));
    assert!(vs.contains(&(
        "checked",
        vec!["source.cs", "keyword.operator.expression.checked.cs"]
    )));
    let zed = captures(CSharp, code);
    assert!(
        zed.windows(2)
            .any(|parts| parts == [("static", "keyword"), ("static", "keyword")])
    );
    for word in ["this", "in", "checked"] {
        assert!(zed.contains(&(word, "keyword")));
    }
}
