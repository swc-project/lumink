use super::{captures, stacks};
use lumink_scanners::nushell::Nushell;

/// Keep full stacks, checking both the root and each scope suffix here.
fn local_scopes(source: &str) -> Vec<(&str, Vec<&'static str>)> {
    let mut runs = stacks(Nushell, source);
    for (_, scopes) in &mut runs {
        assert_eq!(scopes.remove(0), "source.nushell");
        for scope in scopes {
            *scope = scope.strip_suffix(".nushell").unwrap();
        }
    }
    runs
}

#[test]
fn command_positions_distinguish_arguments_predicates_and_subcommands() {
    let source = "ls -a | where size > 1kb | to json";
    assert_eq!(
        captures(Nushell, source),
        [
            ("ls", "function"),
            ("ls", "function.builtin"),
            ("-", "punctuation.delimiter"),
            ("a", "attribute"),
            ("|", "operator"),
            ("where", "function.builtin"),
            ("size", "variable.parameter"),
            (">", "operator"),
            ("1", "number"),
            ("kb", "variable.parameter"),
            ("|", "operator"),
            ("to", "function"),
            ("to", "function.builtin"),
            ("json", "string"),
            ("json", "variable.parameter"),
        ]
    );
    let cmd = "meta.command";
    let builtin = "support.function.builtin";
    let flag = "variable.parameter";
    assert_eq!(
        local_scopes(source),
        [
            ("ls", vec![cmd, builtin]),
            (" ", vec![cmd]),
            ("-", vec![cmd, flag, "punctuation.definition.parameter"]),
            ("a", vec![cmd, flag]),
            (" ", vec![cmd]),
            ("|", vec!["keyword.control.pipe"]),
            (" ", vec![]),
            ("where", vec![cmd, builtin]),
            (" ", vec![cmd]),
            ("size", vec![cmd, "string.bare"]),
            (" ", vec![cmd]),
            (">", vec![cmd, "keyword.operator.expression.comparison"]),
            (" ", vec![cmd]),
            ("1kb", vec![cmd, "constant.numeric"]),
            (" ", vec![cmd]),
            ("|", vec!["keyword.control.pipe"]),
            (" ", vec![]),
            ("to json", vec![cmd, builtin]),
        ]
    );
}

#[test]
fn interpolation_keeps_the_string_and_command_around_embedded_expressions() {
    let source = r#"print $"Hi ($env.USER)\n""#;
    let cmd = "meta.command";
    let string = "string.interpolated.double";
    let expr = "meta.embedded.line";
    assert_eq!(
        local_scopes(source),
        [
            ("print", vec![cmd, "support.function.builtin"]),
            (" ", vec![cmd]),
            (
                "$\"",
                vec![cmd, string, "punctuation.definition.string.begin"]
            ),
            ("Hi ", vec![cmd, string]),
            (
                "(",
                vec![cmd, string, expr, "punctuation.section.embedded.begin"]
            ),
            ("$env", vec![cmd, string, expr, "variable.language"]),
            (".USER", vec![cmd, string, expr, "variable.other.member"]),
            (
                ")",
                vec![cmd, string, expr, "punctuation.section.embedded.end"]
            ),
            ("\\n", vec![cmd, string, "constant.character.escape"]),
            ("\"", vec![cmd, string, "punctuation.definition.string.end"]),
        ]
    );
    assert_eq!(
        captures(Nushell, source),
        [
            ("print", "function"),
            ("print", "function.builtin"),
            ("$\"", "string"),
            ("Hi ", "string"),
            ("(", "variable.parameter"),
            ("(", "punctuation.bracket"),
            ("$env.USER", "none"),
            ("$", "punctuation.special"),
            ("env", "constant"),
            (".USER", "variable.parameter"),
            (".", "punctuation.delimiter"),
            (")", "variable.parameter"),
            (")", "punctuation.bracket"),
            ("\\n", "constant.character.escape"),
            ("\"", "string"),
        ]
    );
}

#[test]
fn function_and_closure_parameter_scopes_end_before_their_bodies() {
    let source =
        "export def scale [xs: list<int>, --factor(-f) = 2] { $xs | each { |x| $x * $factor } }";
    let runs = local_scopes(source);
    let scope = |text| runs.iter().find(|(s, _)| *s == text).unwrap().1.as_slice();
    let params = "meta.function.parameters";
    let body = "meta.function.body";
    let cmd = "meta.command";
    let block = "meta.expression.braced";
    assert_eq!(scope("export def"), ["storage.type.function"]);
    assert_eq!(scope("scale"), ["entity.name.function"]);
    assert_eq!(scope("xs"), [params, "variable.parameter"]);
    assert_eq!(scope("int"), [params, "meta.list", "entity.name.type"]);
    assert_eq!(scope("factor(-f)"), [params, "variable.parameter"]);
    assert_eq!(scope("2"), [params, "default.value", "constant.numeric"]);
    assert_eq!(scope("$xs"), [body, "variable.other"]);
    assert_eq!(
        scope("x"),
        [
            body,
            cmd,
            block,
            "meta.closure.parameters",
            "variable.parameter"
        ]
    );
    assert_eq!(scope("$factor"), [body, cmd, block, "variable.other"]);
    let zed = captures(Nushell, source);
    assert!(zed.contains(&("export", "keyword.modifier")));
    assert!(zed.contains(&("def", "keyword.function")));
    assert!(zed.contains(&("list", "type.enum")));
    assert!(zed.contains(&("factor", "attribute")));
    assert!(zed.contains(&("f", "attribute")));
    assert!(zed.contains(&("x", "variable.parameter")));
}

#[test]
fn parameter_and_flag_equals_keep_both_captures_and_their_contextual_scope() {
    let src = "def show [--size(-s): int = 2] { let x = $size }\nshow --size=3\nshow -s=4";
    let kinds: Vec<_> = captures(Nushell, src)
        .into_iter()
        .filter_map(|(s, kind)| (s == "=").then_some(kind))
        .collect();
    let op = "operator";
    let punct = "punctuation.special";
    assert_eq!(kinds, [op, punct, op, op, punct, op, punct]);

    let scopes: Vec<_> = local_scopes(src)
        .into_iter()
        .filter_map(|(s, stack)| (s == "=").then_some(stack))
        .collect();
    let assignment = "keyword.operator.expression.assignment";
    let flag = vec![
        "meta.command",
        "variable.parameter",
        "punctuation.separator.flag-value",
    ];
    assert_eq!(
        scopes,
        [
            vec!["meta.function.parameters", "default.value", assignment],
            vec!["meta.function.body", assignment],
            flag.clone(),
            flag,
        ]
    );
}

#[test]
fn records_and_lists_use_values_and_nested_pipeline_heads() {
    let source = "let xs = {name: '天', nums: [1, 2, (ls | length)], ok: true} # hi";
    let runs = local_scopes(source);
    let scope = |text| runs.iter().find(|(s, _)| *s == text).unwrap().1.as_slice();
    let block = "meta.expression.braced";
    let entry = "meta.record-entry";
    let table = "meta.table";
    assert_eq!(scope("name"), [block, entry, "meta.object-literal.key"]);
    assert_eq!(scope("天"), [block, entry, "string.quoted.single"]);
    assert_eq!(scope("1"), [block, entry, table, "constant.numeric"]);
    assert_eq!(
        scope("length"),
        [
            block,
            entry,
            table,
            "meta.expression.parenthesis",
            "meta.command",
            "support.function.builtin"
        ]
    );
    assert_eq!(scope("true"), [block, entry, "constant.language"]);
    assert_eq!(scope("# hi"), ["comment"]);
    let zed = captures(Nushell, source);
    assert!(zed.contains(&("xs", "variable")));
    assert!(zed.contains(&("nums", "property")));
    assert!(zed.contains(&("length", "function.builtin")));
    assert!(zed.contains(&("true", "constant.builtin")));
}

#[test]
fn raw_strings_external_commands_and_ranges_do_not_leak() {
    let source = "let x = r##'($in)'#'##\r\n^git log --limit=3; 1..=4";
    let zed = captures(Nushell, source);
    assert!(zed.contains(&("r##'($in)'#'##", "string")));
    assert!(!zed.contains(&("in", "special")));
    assert!(zed.contains(&("git", "function")));
    assert!(zed.contains(&("limit", "attribute")));
    assert!(zed.contains(&("..=", "operator")));
    let runs = local_scopes(source);
    assert!(runs.contains(&("($in)'#", vec!["string.raw"])));
    assert!(runs.contains(&("git", vec!["meta.command", "entity.name.function.external"])));
    assert!(runs.contains(&("..=", vec!["keyword.operator.expression.range"])));
    assert!(runs.contains(&("4", vec!["constant.numeric"])));
}

#[test]
fn unfinished_groups_have_bounded_depth_and_balanced_stacks() {
    for source in [
        "def greet [name: string = \"天\\u{1f44b}\"] { print $\"Hi ($name.名",
        "[{値: [$in, (ls | where size > 2kb | each {|x| $x.name?})]}]",
        "let x = 0x[41 42 # 注\r\n43]; where x => (foo",
    ] {
        for (end, _) in source.char_indices().chain([(source.len(), '\0')]) {
            let _ = captures(Nushell, &source[..end]);
            let _ = local_scopes(&source[..end]);
        }
    }
    let deep = format!("{}$in{}", "(".repeat(4096), ")".repeat(4096));
    assert!(captures(Nushell, &deep).contains(&("in", "special")));
    assert!(
        local_scopes(&deep)
            .iter()
            .all(|(_, stack)| stack.len() < 64)
    );
}

#[test]
fn a_redirected_pipeline_stays_inside_its_module_and_function() {
    let source =
        "module tools { export def log [] { ^git log e>| lines } }\nlet today = 2025-01-02";
    let zed = captures(Nushell, source);
    assert!(zed.contains(&("e>|", "operator")));
    assert!(zed.contains(&("lines", "function.builtin")));
    assert!(zed.contains(&("2025-01-02", "number")));
    let runs = local_scopes(source);
    let module = "meta.module";
    let body = "meta.function.body";
    let cmd = "meta.command";
    assert!(runs.contains(&(
        "git",
        vec![module, body, cmd, "entity.name.function.external"]
    )));
    assert!(runs.contains(&(
        "e>|",
        vec![module, body, cmd, "keyword.control.redirection"]
    )));
    assert!(runs.contains(&("lines", vec![module, body, cmd, "support.function.builtin"])));
    assert!(runs.contains(&("2025-01-02", vec!["constant.numeric"])));
}

#[test]
fn spaced_flag_alias_preserves_following_types_and_rest_parameters() {
    let source = "export def --env tag [--count (-c): int = 2, ...labels: string] -> list<string> { $labels }";
    let names = captures(Nushell, source);
    for pair in [
        ("c", "attribute"),
        ("int", "type"),
        ("labels", "variable.parameter"),
        ("list", "type.enum"),
    ] {
        assert!(names.contains(&pair), "{pair:?}");
    }
    let tm = local_scopes(source);
    assert!(tm.contains(&("--env", vec!["storage.modifier"])));
    assert!(tm.iter().any(|(word, path)| *word == "int"
        && path.ends_with(&["meta.function.parameters", "entity.name.type"])));
    assert!(
        tm.iter()
            .any(|(word, path)| *word == "list"
                && path.ends_with(&["meta.list", "entity.name.type"]))
    );
    super::check_prefixes(Nushell, source);
}
