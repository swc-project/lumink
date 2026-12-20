use super::{captures, stacks};
use lumink_scanners::fish::Fish;

fn words<'a>(tokens: &[(&'a str, &str)], kind: &str) -> Vec<&'a str> {
    tokens
        .iter()
        .filter_map(|&(word, name)| (name == kind).then_some(word))
        .collect()
}

#[test]
fn quoted_slices_and_substitutions_keep_each_editor_layer() {
    let source = r#"echo "$argv[1] $(date)""#;
    assert_eq!(
        captures(Fish, source),
        [
            ("echo", "primary"),
            ("echo", "function"),
            (r#""$argv[1] $(date)""#, "string"),
            ("$argv[1]", "variable.special"),
            ("[1]", "variable.special"),
            ("1", "number"),
            ("$", "punctuation.special"),
            ("date", "primary"),
            ("date", "function"),
        ]
    );

    let root = "source.fish";
    let command = "support.function.command.fish";
    let quoted = "string.quoted.double.fish";
    let builtin = "variable.language.fish";
    let slice = "meta.embedded.slice.fish";
    let interpolation = "variable.interpolation.string.fish";
    let subshell = "meta.embedded.subshell.fish";
    assert_eq!(
        stacks(Fish, source),
        [
            ("echo", vec![root, command]),
            (" ", vec![root]),
            (
                "\"",
                vec![root, quoted, "punctuation.definition.string.begin.fish"]
            ),
            (
                "$",
                vec![
                    root,
                    quoted,
                    builtin,
                    "punctuation.definition.variable.fish"
                ]
            ),
            ("argv", vec![root, quoted, builtin, builtin]),
            (
                "[",
                vec![
                    root,
                    quoted,
                    builtin,
                    slice,
                    interpolation,
                    "punctuation.definition.slice.begin.fish"
                ]
            ),
            ("1", vec![root, quoted, builtin, slice, interpolation]),
            (
                "]",
                vec![
                    root,
                    quoted,
                    builtin,
                    slice,
                    interpolation,
                    "punctuation.definition.slice.end.fish"
                ]
            ),
            (" ", vec![root, quoted]),
            (
                "$(",
                vec![
                    root,
                    quoted,
                    subshell,
                    "punctuation.definition.subshell.begin.fish"
                ]
            ),
            ("date", vec![root, quoted, subshell, command]),
            (
                ")",
                vec![
                    root,
                    quoted,
                    subshell,
                    "punctuation.definition.subshell.end.fish"
                ]
            ),
            (
                "\"",
                vec![root, quoted, "punctuation.definition.string.end.fish"]
            ),
        ]
    );
}

#[test]
fn commands_resume_after_substitutions_pipes_and_redirections() {
    let source = "echo $name[1..-1] (date) 2> /dev/null | string trim; return $status";
    assert_eq!(
        captures(Fish, source),
        [
            ("echo", "primary"),
            ("echo", "function"),
            ("$name[1..-1]", "variable.special"),
            ("[1..-1]", "variable.special"),
            ("1", "number"),
            ("-1", "number"),
            ("date", "primary"),
            ("date", "function"),
            ("2> /dev/null", "operator"),
            ("/dev/null", "primary"),
            ("|", "keyword"),
            ("string", "primary"),
            ("string", "function"),
            ("trim", "primary"),
            (";", "keyword"),
            ("return $status", "keyword"),
            ("$status", "variable.special"),
        ]
    );
    let runs = stacks(Fish, source);
    let root = "source.fish";
    assert!(runs.contains(&(
        "date",
        vec![
            root,
            "meta.embedded.subshell.fish",
            "support.function.command.fish"
        ]
    )));
    assert!(runs.contains(&("2>", vec![root, "keyword.operator.redirect.fish"])));
    assert!(runs.contains(&(
        "/dev/null",
        vec![root, "keyword.operator.redirect.target.fish"]
    )));
    assert!(runs.contains(&("return", vec![root, "keyword.control.fish"])));
}

#[test]
fn control_words_are_contextual_and_assignments_preserve_command_position() {
    let source = r#"function greet --argument-names who
    for i in 1 2
        if not test "$i" = 2; or continue; end
        LANG=C echo if in end --color=auto && echo $who
    end
end"#;
    let tokens = captures(Fish, source);
    assert_eq!(
        words(&tokens, "keyword"),
        [
            "function", "for", "in", "if", ";", "continue", ";", "end", "end", "end"
        ]
    );
    assert_eq!(words(&tokens, "operator"), ["not", "or", "&&"]);
    assert_eq!(
        words(&tokens, "constant"),
        ["--argument-names", "=", "--color=auto"]
    );
    assert_eq!(words(&tokens, "function"), ["test", "echo", "echo"]);
    assert!(tokens.contains(&("greet", "primary")));
    assert!(stacks(Fish, source).contains(&("--color", vec!["source.fish", "source.option.fish"])));
}

#[test]
fn quotes_do_not_turn_literals_into_substitutions_or_comments() {
    let source = r#"echo "(literal) $(printf %s (date)) \$x \n" '$argv \' \\ (raw)' a#b foo\ bar \u4e2d \🦀 # ok"#;
    let tokens = captures(Fish, source);
    assert_eq!(words(&tokens, "function"), ["echo", "printf", "date"]);
    assert!(words(&tokens, "variable.special").is_empty());
    assert_eq!(words(&tokens, "comment"), ["# ok"]);
    assert_eq!(
        words(&tokens, "string.escape"),
        [r"\$", r"\'", r"\\", r"\ ", r"\u4e2d", r"\🦀"]
    );
    let runs = stacks(Fish, source);
    assert!(runs.contains(&(
        r"\u4e2d",
        vec![
            "source.fish",
            "constant.character.escape.unicode-16-bit.fish"
        ]
    )));
    assert!(runs.contains(&(
        "#",
        vec![
            "source.fish",
            "comment.line.number-sign.fish",
            "punctuation.definition.comment.fish"
        ]
    )));
}

#[test]
fn globs_and_redirects_do_not_consume_adjacent_operators() {
    let source = "echo src/**/*.{fish,sh} a&b \\\r\n 2>&1 | sort -u &";
    let tokens = captures(Fish, source);
    assert_eq!(
        words(&tokens, "operator"),
        ["**", "*", "{", ",", "}", "2>&1"]
    );
    assert_eq!(words(&tokens, "keyword"), ["|", "&"]);
    assert_eq!(words(&tokens, "function"), ["echo", "sort"]);
    assert!(tokens.contains(&("a&b", "primary")));
    assert!(tokens.contains(&("\\\r\n", "string.escape")));
    let runs = stacks(Fish, source);
    assert!(runs.contains(&("**", vec!["source.fish", "keyword.operator.glob.fish"])));
    assert!(runs.contains(&(
        "2>&1",
        vec!["source.fish", "keyword.operator.redirect.fish"]
    )));
    assert!(runs.contains(&("&", vec!["source.fish", "keyword.operator.background.fish"])));
}

#[test]
fn indirect_variables_nested_indices_and_recovery() {
    let source = "echo $$items[$argv[1]][-2..] $数据[3\r\necho $数据";
    assert_eq!(
        captures(Fish, source),
        [
            ("echo", "primary"),
            ("echo", "function"),
            ("$$items[$argv[1]][-2..]", "variable.special"),
            ("$items", "variable.special"),
            ("[$argv[1]]", "variable.special"),
            ("$argv[1]", "variable.special"),
            ("[1]", "variable.special"),
            ("1", "number"),
            ("[-2..]", "variable.special"),
            ("-2", "number"),
            ("$数据[3", "variable.special"),
            ("[3", "variable.special"),
            ("3", "number"),
            ("echo", "primary"),
            ("echo", "function"),
            ("$数据", "variable.special"),
        ]
    );
    let runs = stacks(Fish, source);
    assert_eq!(
        runs.last().unwrap(),
        &("数据", vec!["source.fish", "variable.other.normal.fish"])
    );

    // Excessive or unfinished nesting must not leave an open layer behind.
    for opener in ["(echo ", "$a[", "\"$(echo "] {
        let source = opener.repeat(512);
        let _ = captures(Fish, &source);
        assert!(!stacks(Fish, &source).is_empty());
    }
}
