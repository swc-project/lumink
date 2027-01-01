use super::{captures, stacks};
use lumink_scanners::fsharp::FSharp;

#[test]
fn curried_parameters_have_distinct_captures_and_a_shared_textmate_run() {
    let text = "let add x y = x + y";
    assert_eq!(
        captures(FSharp, text),
        [
            ("let", "keyword"),
            ("add", "function"),
            ("add", "function"),
            ("x", "variable.parameter"),
            ("y", "variable.parameter"),
            ("=", "operator"),
            ("+", "operator"),
        ]
    );
    let root = "source.fsharp";
    let binding = "binding.fsharp";
    let symbol = "keyword.symbol.fsharp";
    assert_eq!(
        stacks(FSharp, text),
        [
            ("let", vec![root, binding, "keyword.fsharp"]),
            (" ", vec![root, binding]),
            ("add", vec![root, binding, "variable.fsharp"]),
            (" x y ", vec![root, binding, "variable.parameter.fsharp"]),
            ("=", vec![root, binding, symbol]),
            (" x ", vec![root]),
            ("+", vec![root, symbol]),
            (" y", vec![root]),
        ]
    );
}

#[test]
fn lambda_parameters_repeat_the_first_capture_in_each_run() {
    for (text, expected) in [
        (
            "fun (a: int) b c _ d e -> a",
            &["a", "a", "a", "b", "c", "d", "d", "e"][..],
        ),
        (
            "fun (a,b) c d () e f -> a",
            &["a", "b", "c", "c", "d", "e", "e", "f"],
        ),
        (
            "fun a b (* gap *) c d -> c",
            &["a", "a", "b", "c", "c", "d"],
        ),
    ] {
        let names: Vec<_> = captures(FSharp, text)
            .into_iter()
            .filter_map(|(name, kind)| (kind == "variable.parameter").then_some(name))
            .collect();
        assert_eq!(names, expected);
        super::check_prefixes(FSharp, text);
    }
    assert_eq!(
        captures(FSharp, "fun x -> x"),
        [
            ("fun", "keyword"),
            ("x", "variable.parameter"),
            ("->", "keyword"),
        ]
    );
    assert!(stacks(FSharp, "fun a b c -> a").contains(&(
        " a b c ",
        vec![
            "source.fsharp",
            "function.anonymous",
            "variable.parameter.fsharp"
        ]
    )));
}

#[test]
fn documentation_paragraphs_exclude_markers_and_blank_lines() {
    let text = "/// 漢字\r\n/// \t\r\n//// banner\r\n// note";
    let root = "source.fsharp";
    let doc = "comment.line.markdown.fsharp";
    let line = "comment.line.double-slash.fsharp";
    assert_eq!(
        stacks(FSharp, text),
        [
            ("///", vec![root, doc]),
            (" 漢字", vec![root, doc, "meta.paragraph.markdown"]),
            ("/// \t", vec![root, doc]),
            ("//// banner", vec![root, line]),
            ("// note", vec![root, line]),
        ]
    );
    assert_eq!(
        captures(FSharp, text),
        [
            ("/// 漢字", "comment.doc"),
            ("/// \t", "comment.doc"),
            ("//// banner", "comment.doc"),
            ("// note", "comment"),
        ]
    );
}

#[test]
fn dotted_imports_retain_namespaces_and_overlapping_type_captures() {
    let text = "open System.IO";
    assert_eq!(
        captures(FSharp, text),
        [
            ("open", "keyword"),
            ("System.IO", "type"),
            ("System.IO", "namespace"),
            ("System", "type"),
            ("System", "type"),
            ("System", "namespace"),
            (".", "punctuation"),
            ("IO", "property"),
            ("IO", "type"),
            ("IO", "namespace"),
        ]
    );
    let root = "source.fsharp";
    let open = "namespace.open.fsharp";
    let name = "entity.name.section.fsharp";
    let dot = "punctuation.separator.namespace-reference.fsharp";
    assert_eq!(
        stacks(FSharp, text),
        [
            ("open", vec![root, open, "keyword.fsharp"]),
            (" ", vec![root, open]),
            ("System", vec![root, open, name]),
            (".", vec![root, open, name, dot]),
            ("IO", vec![root, open, name, name]),
        ]
    );
}

#[test]
fn union_cases_and_pattern_bindings_have_distinct_roles() {
    let text = "type Shape = Circle of float\r\nlet area = function\r\n  | Circle r -> r * r";
    assert_eq!(
        captures(FSharp, text),
        [
            ("type", "keyword"),
            ("Shape", "type"),
            ("=", "operator"),
            ("Circle", "constructor"),
            ("of", "keyword"),
            ("float", "type"),
            ("float", "type"),
            ("let", "keyword"),
            ("area", "function"),
            ("=", "operator"),
            ("function", "keyword"),
            ("|", "keyword"),
            ("Circle", "constructor"),
            ("r", "variable"),
            ("->", "keyword"),
            ("*", "operator"),
        ]
    );
    let runs = stacks(FSharp, text);
    assert!(runs.contains(&(
        "float",
        vec![
            "source.fsharp",
            "du_declaration.fsharp",
            "entity.name.type.fsharp"
        ]
    )));
    assert!(runs.contains(&("->", vec!["source.fsharp", "keyword.symbol.arrow.fsharp"])));
    assert!(
        captures(
            FSharp,
            "let (|Even|Odd|) n = if n % 2 = 0 then Even else Odd"
        )
        .contains(&("(|Even|Odd|)", "function"))
    );
}

#[test]
fn generic_parameters_characters_and_identifier_suffixes_are_unambiguous() {
    let text = "let inline id<'T> (x: 'T) : 'T = x";
    assert_eq!(
        captures(FSharp, text),
        [
            ("let", "keyword"),
            ("inline", "keyword"),
            ("id", "function"),
            ("<", "operator"),
            ("'T", "type"),
            (">", "operator"),
            ("(", "punctuation.bracket"),
            ("x", "variable.parameter"),
            (":", "punctuation.delimiter"),
            ("'T", "type"),
            (")", "punctuation.bracket"),
            (":", "punctuation.delimiter"),
            ("'T", "type"),
            ("=", "operator"),
        ]
    );
    assert_eq!(
        captures(FSharp, r"let name' = 'é', '\n', '\032'"),
        [
            ("let", "keyword"),
            ("name'", "function"),
            ("=", "operator"),
            ("'é'", "constant"),
            (",", "punctuation.delimiter"),
            (r"'\n'", "constant"),
            (",", "punctuation.delimiter"),
            (r"'\032'", "constant"),
        ]
    );
    let sig = stacks(FSharp, "val map: 'T list -> 'U list");
    let typed = vec!["source.fsharp", "binding.fsharp", "entity.name.type.fsharp"];
    assert!(sig.contains(&("'T list ", typed.clone())));
    assert!(sig.contains(&("'U list", typed)));
}

#[test]
fn nested_comments_do_not_end_at_a_multiplication_operator() {
    let text = "(* outer (* inner *) tail *)";
    assert_eq!(captures(FSharp, text), [(text, "comment")]);
    let root = "source.fsharp";
    let block = "comment.block.fsharp";
    assert_eq!(
        stacks(FSharp, text),
        [
            ("(*", vec![root, block, block]),
            (" outer ", vec![root, block]),
            ("(*", vec![root, block, block, block]),
            (" inner ", vec![root, block, block]),
            ("*)", vec![root, block, block, block]),
            (" tail ", vec![root, block]),
            ("*)", vec![root, block, block]),
        ]
    );
    assert_eq!(
        captures(FSharp, "/// docs\r\n(* (*) *) true"),
        [
            ("/// docs", "comment.doc"),
            ("(* (*) *)", "comment"),
            ("true", "boolean")
        ]
    );
}

#[test]
fn interpolation_keeps_the_outer_string_and_printf_boundaries() {
    let text = r#"$"hi {x + 1:D2} %d{v} {{lit}}""#;
    assert_eq!(
        captures(FSharp, text),
        [
            (text, "string"),
            ("{", "punctuation.bracket"),
            ("{", "punctuation.special"),
            ("+", "operator"),
            ("1", "number"),
            (":", "punctuation.delimiter"),
            ("D2", "string.special"),
            ("}", "punctuation.bracket"),
            ("}", "punctuation.special"),
            ("%d{", "string.special"),
            ("}", "punctuation.bracket"),
            ("}", "punctuation.special"),
        ]
    );
    let root = "source.fsharp";
    let body = "string.quoted.double.fsharp";
    assert_eq!(
        stacks(FSharp, text),
        [
            ("$", vec![root]),
            (
                "\"",
                vec![root, body, "punctuation.definition.string.begin.fsharp"]
            ),
            ("hi {x + 1:D2} ", vec![root, body]),
            (
                "%d",
                vec![
                    root,
                    body,
                    "entity.name.type.format.specifier.fsharp",
                    "keyword.format.specifier.fsharp"
                ]
            ),
            ("{v} {{lit}}", vec![root, body]),
            (
                "\"",
                vec![root, body, "punctuation.definition.string.end.fsharp"]
            ),
        ]
    );
    let strings = stacks(FSharp, r#""a\n" @"b""c" """d\n""""#);
    assert!(strings.contains(&(
        r"\n",
        vec![root, body, "constant.character.string.escape.fsharp"]
    )));
    assert!(strings.contains(&(
        "\"\"",
        vec![
            root,
            "string.quoted.literal.fsharp",
            "constant.character.string.escape.fsharp"
        ]
    )));
    assert!(strings.contains(&(r"d\n", vec![root, "string.quoted.triple.fsharp"])));
}

#[test]
fn computation_expressions_and_numbers_have_editor_specific_boundaries() {
    let text = "let! x = task { return! f 1 }";
    assert_eq!(
        captures(FSharp, text),
        [
            ("let", "keyword"),
            ("!", "keyword"),
            ("x", "function"),
            ("=", "operator"),
            ("task", "keyword"),
            ("{", "punctuation.bracket"),
            ("return!", "keyword"),
            ("f", "function"),
            ("1", "number"),
            ("}", "punctuation.bracket"),
        ]
    );
    let runs = stacks(FSharp, text);
    assert!(runs.contains(&(
        "task",
        vec!["source.fsharp", "cexpr.fsharp", "keyword.fsharp"]
    )));
    assert!(runs.contains(&("return", vec!["source.fsharp", "keyword.control"])));
    assert_eq!(
        captures(FSharp, "[|0x2auy; 1_000L; 3.14m|]"),
        [
            ("[|", "punctuation.bracket"),
            ("0x2auy", "number"),
            (";", "punctuation.delimiter"),
            ("1_000L", "number"),
            (";", "punctuation.delimiter"),
            ("3.14m", "number"),
            ("|]", "punctuation.bracket")
        ]
    );
}

#[test]
fn truncated_declarations_and_literals_close_all_layers() {
    for text in [
        "#r \"nuget: lib\"\r\n[<Obsolete(\"旧\")>]\r\nlet ``名 😀`` (a: 'T) = $\"{f a:N2}\"",
        "let y = [1..10] |> List.map (fun x -> x + 1)\r\n(* (* nested *)",
        "type T = Case of string | Pair of x: int * y: int",
        "type Alias = A.B\r\ntype T = A of open X\r\nlet a = @\"a\"\"b\"",
    ] {
        for end in (0..=text.len()).filter(|&n| text.is_char_boundary(n)) {
            captures(FSharp, &text[..end]);
            stacks(FSharp, &text[..end]);
        }
    }
    for text in ["(*".repeat(2048), "$\"{".repeat(2048)] {
        captures(FSharp, &text);
        stacks(FSharp, &text);
    }
}
