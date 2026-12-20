use super::{captures, stacks};
use lumink_scanners::just::Just;

const ROOT: &str = "source.just";
const SHELL: &str = "source.shell";
const INTERPOLATION: &str = "string.interpolated.escaping.just";
const MARK: &str = "string.interpolated.escape.just";

#[test]
fn declarations_operators_and_settings_use_the_just_vocabulary() {
    let source = "import? 'lib.just'\nmod? util\nalias b := build\nset dotenv-load := true\n\
                  export OUT := justfile_directory() / \"out\\n\" # path";
    assert_eq!(
        captures(Just, source),
        [
            ("import", "keyword.control.import"),
            ("?", "operator"),
            ("'lib.just'", "string"),
            ("mod", "keyword.directive"),
            ("?", "operator"),
            ("util", "namespace"),
            ("alias", "keyword"),
            ("b", "variable"),
            (":=", "operator"),
            ("set", "keyword"),
            ("dotenv-load", "keyword"),
            (":=", "operator"),
            ("true", "constant.builtin.boolean"),
            ("export", "keyword.control.import"),
            ("OUT", "variable"),
            (":=", "operator"),
            ("justfile_directory", "function"),
            ("(", "punctuation.bracket"),
            (")", "punctuation.bracket"),
            ("/", "operator"),
            ("\"out\\n\"", "string"),
            ("\\n", "constant.character.escape"),
            ("# path", "comment.line"),
        ]
    );
    let quoted = "string.quoted.double.just";
    assert_eq!(
        stacks(Just, "export OUT := justfile_directory() / \"out\\n\""),
        [
            ("export", vec![ROOT, "keyword.other.reserved.just"]),
            (" ", vec![ROOT]),
            ("OUT", vec![ROOT, "variable.other.just"]),
            (" ", vec![ROOT]),
            (":=", vec![ROOT, "keyword.operator.assignment.just"]),
            (" ", vec![ROOT]),
            (
                "justfile_directory",
                vec![ROOT, "support.function.builtin.just"]
            ),
            ("() ", vec![ROOT]),
            ("/", vec![ROOT, "keyword.operator.path-join.just"]),
            (" ", vec![ROOT]),
            ("\"", vec![ROOT, quoted, quoted]),
            ("out", vec![ROOT, quoted]),
            ("\\n", vec![ROOT, quoted, "constant.character.escape.just"]),
            ("\"", vec![ROOT, quoted]),
        ]
    );
}

#[test]
fn parameters_defaults_and_dependency_arguments_have_distinct_roles() {
    let source = "[linux, private]\n@build $target='dbg' *args: clean (test target) && fmt";
    assert_eq!(
        captures(Just, source),
        [
            ("[", "punctuation.bracket"),
            ("linux", "attribute"),
            (",", "punctuation.delimiter"),
            ("private", "attribute"),
            ("]", "punctuation.bracket"),
            ("@", "operator"),
            ("build", "function"),
            ("$", "operator"),
            ("target", "variable.parameter"),
            ("=", "operator"),
            ("'dbg'", "string"),
            ("*", "operator"),
            ("args", "variable.parameter"),
            (":", "operator"),
            ("clean", "function"),
            ("(", "punctuation.bracket"),
            ("test", "function"),
            ("target", "variable"),
            (")", "punctuation.bracket"),
            ("&&", "operator"),
            ("fmt", "function"),
        ]
    );
    let runs = stacks(Just, source);
    for (text, scope) in [
        ("private", "support.function.system.just"),
        ("@", "keyword.other.recipe.prefix.just"),
        ("*", "keyword.other.recipe.variadic.just"),
        ("target", "variable.parameter.recipe.just"),
        ("=", "keyword.operator.default.just"),
        (":", "keyword.operator.recipe.end.just"),
        ("test", "entity.name.function.just"),
        ("&&", "keyword.operator.and.just"),
    ] {
        assert!(runs.contains(&(text, vec![ROOT, scope])));
    }
}

#[test]
fn nested_interpolation_preserves_the_enclosing_shell_quote() {
    let source = "hi:\r\n    @-echo \"👋 {{name}} $USER\"";
    assert_eq!(
        captures(Just, source),
        [
            ("hi", "function"),
            (":", "operator"),
            ("@-", "operator"),
            ("echo", "string"),
            ("echo", "function"),
            ("\"👋 {{name}} $USER\"", "string"),
            ("{{", "punctuation.bracket"),
            ("name", "variable"),
            ("}}", "punctuation.bracket"),
            ("$", "operator"),
            ("$", "punctuation.special"),
            ("USER", "variable"),
        ]
    );
    let quote = [
        ROOT,
        SHELL,
        "meta.statement.shell",
        "meta.statement.command.shell",
        "meta.argument.shell",
        "string.quoted.double.shell",
    ];
    let runs = stacks(Just, source);
    assert!(runs.contains(&("@", vec![ROOT, "keyword.operator.quiet.just"])));
    assert!(runs.contains(&("-", vec![ROOT, "keyword.operator.error-suppression.just"])));
    assert!(runs.contains(&("{{", [quote.as_slice(), &[INTERPOLATION, MARK]].concat())));
    assert!(runs.contains(&("name", [quote.as_slice(), &[INTERPOLATION]].concat())));
    assert!(runs.contains(&(
        "USER",
        [quote.as_slice(), &["variable.other.normal.shell"]].concat()
    )));
}

#[test]
fn only_format_strings_interpolate_in_expressions() {
    // Just 1.59 --dump distinguishes ordinary strings from f-prefixed ones,
    // including when a pair of braces appears inside a quoted expression.
    let source = r#"plain := "{{name}}"
formatted := f'{{ if x == "}}" { a } else { b } }} {{{{'
note := """first
# still a string \u{2728}
last""""#;
    assert_eq!(
        captures(Just, source),
        [
            ("plain", "variable"),
            (":=", "operator"),
            ("\"{{name}}\"", "string"),
            ("formatted", "variable"),
            (":=", "operator"),
            ("f'{{ if x == \"}}\" { a } else { b } }} {{{{'", "string"),
            ("{{", "punctuation.bracket"),
            ("if", "keyword.control.conditional"),
            ("x", "variable"),
            ("==", "operator"),
            ("\"}}\"", "string"),
            ("{", "punctuation.bracket"),
            ("a", "variable"),
            ("}", "punctuation.bracket"),
            ("else", "keyword.control.conditional"),
            ("{", "punctuation.bracket"),
            ("b", "variable"),
            ("}", "punctuation.bracket"),
            ("}}", "punctuation.bracket"),
            ("{{{{", "constant.character.escape"),
            ("note", "variable"),
            (":=", "operator"),
            (
                "\"\"\"first\n# still a string \\u{2728}\nlast\"\"\"",
                "string"
            ),
            ("\\u{2728}", "constant.character.escape"),
        ]
    );
    let s = "string.quoted.single.just";
    assert_eq!(
        stacks(Just, "x := f'{{name}}'"),
        [
            ("x", vec![ROOT, "variable.other.just"]),
            (" ", vec![ROOT]),
            (":=", vec![ROOT, "keyword.operator.assignment.just"]),
            (" ", vec![ROOT]),
            ("f", vec![ROOT, s, "constant.character.expanded.just"]),
            ("'", vec![ROOT, s, s]),
            ("{{", vec![ROOT, s, INTERPOLATION, MARK]),
            ("name", vec![ROOT, s, INTERPOLATION]),
            ("}}", vec![ROOT, s, INTERPOLATION, MARK]),
            ("'", vec![ROOT, s]),
        ]
    );
}

#[test]
fn shell_selection_is_local_to_the_correct_command_kind() {
    let source = "set shell := ['bash', '-c']\nset script-interpreter := ['zsh']\n\
                  version := `cat <(date)`\n\
                  build:\n  shopt -s globstar\n\
                  [script]\nclean:\n  setopt globdots\n\
                  show:\n  #!/usr/bin/env -S sh -eu\n  cat <(pwd)\n\
                  final:\n  cat <(id)";
    let out = captures(Just, source);
    assert!(out.contains(&("`cat <(date)`", "string")));
    assert!(out.contains(&("<(date)", "embedded")));
    assert!(out.contains(&("#!/usr/bin/env -S sh -eu", "keyword.directive")));
    assert!(!out.contains(&("<(pwd)", "embedded")));
    assert!(out.contains(&("<(id)", "embedded")));
    let runs = stacks(Just, source);
    for command in ["shopt", "setopt"] {
        assert!(runs.iter().any(|(text, names)| *text == command
            && names.last() == Some(&"support.function.builtin.shell")));
    }
    assert!(runs.contains(&("`", vec![ROOT, "string.interpolated.just"])));
}

#[test]
fn scripts_strip_the_recipe_indent_and_keep_non_shell_commands_opaque() {
    let source = "show:\n    #!/usr/bin/env bash\n    cat <<END\n    {{greet}}\n    END\n    echo ok\n\
                  [script('python3')]\nhello:\n    print('{{who}} $HOME')\n\
                  after:\n    echo $HOME";
    let out = captures(Just, source);
    assert!(out.contains(&("{{greet}}\n", "string")));
    assert!(out.contains(&("greet", "variable")));
    assert!(out.contains(&("ok", "string")));
    assert!(out.contains(&("who", "variable")));
    assert_eq!(out.iter().filter(|(t, _)| *t == "HOME").count(), 1);
    let runs = stacks(Just, source);
    assert!(runs.contains(&("who", vec![ROOT, "source.python", INTERPOLATION])));
    assert!(runs.contains(&(" $HOME')", vec![ROOT, "source.python"])));
}

#[test]
fn multiline_holes_escaped_braces_and_continuations_preserve_offsets() {
    let source = "greet:\r\n  echo {{{{ \\[ {{\r\n    quote('👋}}')\r\n  }} \\\r\n    \"$USER\"\r\n\
                  again:\r\n  echo ok";
    let out = captures(Just, source);
    for token in [
        ("{{{{", "constant.character.escape"),
        ("quote", "function"),
        ("'👋}}'", "string"),
        ("USER", "variable"),
        ("again", "function"),
    ] {
        assert!(out.contains(&token));
    }
    let runs = stacks(Just, source);
    assert!(
        runs.iter()
            .any(|(text, names)| *text == "quote" && names.contains(&INTERPOLATION))
    );
    assert!(runs.contains(&("again", vec![ROOT, "entity.name.function.just"])));
}

#[test]
fn directive_names_can_also_declare_recipes() {
    // These declarations are accepted as recipes by Just 1.59.
    let source = "set key:\n  echo {{key}}\nalias arg:\n  echo {{arg}}\n@_debug:\n  true";
    let out = captures(Just, source);
    assert!(out.contains(&("set", "function")));
    assert!(out.contains(&("alias", "function")));
    assert!(out.contains(&("arg", "variable.parameter")));
    assert!(out.contains(&("_debug", "function")));
    let runs = stacks(Just, source);
    assert!(runs.contains(&("_", vec![ROOT, "keyword.other.recipe.prefix.just"])));
    assert!(runs.contains(&("debug", vec![ROOT, "entity.name.function.just"])));
}

#[test]
fn custom_calls_and_ignored_comments_do_not_claim_builtins_or_variables() {
    let source = "set ignore-comments\nvalue := greeting(env('USER'))\nhello:\n  # {{hidden}}\n  echo {{value}}";
    let out = captures(Just, source);
    assert!(out.contains(&("greeting", "function")));
    assert!(out.contains(&("# {{hidden}}", "comment.line")));
    assert!(!out.contains(&("hidden", "variable")));
    let runs = stacks(Just, source);
    assert!(runs.contains(&("env", vec![ROOT, "support.function.builtin.just"])));
    assert!(runs.contains(&("greeting", vec![ROOT, "entity.name.function.just"])));
}

#[test]
fn prefixes_and_unfinished_substitutions_keep_stacks_balanced() {
    let partial = "one:\r\n  echo {{name\r\ntwo:\r\n  true";
    assert!(captures(Just, partial).contains(&("two", "function")));
    assert!(stacks(Just, partial).contains(&("two", vec![ROOT, "entity.name.function.just"])));
    let source = "\u{feff}[script('bash')]\r\nsend +args:\r\n  echo \"{{f'{{变量}}'}}\" $(echo {{args}}) 👋\r\n";
    super::check_prefixes(Just, source);
    for input in ["f'{{".repeat(250), "(".repeat(2000), "echo `".repeat(200)] {
        let text = format!("task:\n    echo {{{{ {input}");
        captures(Just, &text);
        stacks(Just, &text);
    }
}
