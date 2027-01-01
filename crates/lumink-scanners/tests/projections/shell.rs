use super::{captures, stacks};
use lumink_core::{InvalidOutput, Language};
use lumink_scanners::{
    bash::Bash, bats::Bats, ksh::Ksh, sh::Sh, shellsession::ShellSession, zsh::Zsh,
};

#[test]
fn only_ansi_quotes_group_numeric_and_control_escapes() {
    let source = r#"printf $'\x41a \1012 \u00AD \U0001F600 \cA \\ \é' '\x41' "\101""#;
    let escapes: Vec<_> = stacks(Bash, source)
        .into_iter()
        .filter_map(|(text, names)| {
            (names.last() == Some(&"constant.character.escape.ansi-c.shell")).then_some(text)
        })
        .collect();
    assert_eq!(
        escapes,
        [
            r"\x41",
            r"\101",
            r"\u00AD",
            r"\U0001F600",
            r"\cA",
            r"\\",
            r"\é"
        ]
    );
    assert!(
        captures(Bash, source).contains(&(r"$'\x41a \1012 \u00AD \U0001F600 \cA \\ \é'", "string"))
    );
    super::check_prefixes(Bash, source);
}

#[test]
fn command_positions_and_expansion_delimiters_follow_the_zed_query() {
    let source = "#!/bin/sh\nA=1 echo -n \"${A:-$(date)}\" \"$?\" # end\n";
    assert_eq!(
        captures(Sh, source),
        [
            ("#!/bin/sh", "comment"),
            ("#!/bin/sh", "keyword.directive"),
            ("A", "variable"),
            ("=", "operator"),
            ("1", "number"),
            ("echo", "string"),
            ("echo", "function"),
            ("-n", "string"),
            ("-n", "constant"),
            ("\"${A:-$(date)}\"", "string"),
            ("${A:-$(date)}", "embedded"),
            ("${A:-$(date)}", "embedded"),
            ("${", "punctuation.special"),
            ("A", "variable"),
            ("$(date)", "embedded"),
            ("$(", "punctuation.special"),
            ("date", "string"),
            ("date", "function"),
            (")", "punctuation.bracket"),
            (")", "punctuation.special"),
            ("}", "punctuation.bracket"),
            ("}", "punctuation.special"),
            ("\"$?\"", "string"),
            ("$", "operator"),
            ("$", "punctuation.special"),
            ("?", "variable.special"),
            ("# end", "comment")
        ]
    );
}

#[test]
fn command_and_parameter_scopes_keep_every_textmate_parent() {
    let root = "source.shell";
    let stmt = "meta.statement.shell";
    let cmd = "meta.statement.command.shell";
    let arg = "meta.argument.shell";
    let quote = "string.quoted.double.shell";
    let var = "punctuation.definition.variable.shell";
    let body = "meta.parameter-expansion";
    assert_eq!(
        stacks(Bash, "echo \"${A:-ok}\""),
        [
            (
                "echo",
                vec![
                    root,
                    stmt,
                    cmd,
                    "meta.statement.command.name.shell",
                    "entity.name.function.call.shell",
                    "entity.name.command.shell",
                    "support.function.builtin.shell"
                ]
            ),
            (" ", vec![root, stmt, cmd, arg]),
            (
                "\"",
                vec![
                    root,
                    stmt,
                    cmd,
                    arg,
                    quote,
                    "punctuation.definition.string.begin.shell"
                ]
            ),
            ("$", vec![root, stmt, cmd, arg, quote, var]),
            (
                "{",
                vec![
                    root,
                    stmt,
                    cmd,
                    arg,
                    quote,
                    "punctuation.section.bracket.curly.variable.begin.shell",
                    var
                ]
            ),
            (
                "A",
                vec![
                    root,
                    stmt,
                    cmd,
                    arg,
                    quote,
                    body,
                    "variable.other.normal.shell"
                ]
            ),
            (
                ":-",
                vec![
                    root,
                    stmt,
                    cmd,
                    arg,
                    quote,
                    body,
                    "keyword.operator.expansion.shell"
                ]
            ),
            (
                "ok",
                vec![
                    root,
                    stmt,
                    cmd,
                    arg,
                    quote,
                    body,
                    "variable.other.normal.shell"
                ]
            ),
            (
                "}",
                vec![
                    root,
                    stmt,
                    cmd,
                    arg,
                    quote,
                    "punctuation.section.bracket.curly.variable.end.shell",
                    var
                ]
            ),
            (
                "\"",
                vec![
                    root,
                    stmt,
                    cmd,
                    arg,
                    quote,
                    "punctuation.definition.string.end.shell"
                ]
            ),
        ]
    );
}

#[test]
fn declarations_functions_and_control_flow_restore_command_position() {
    let src = "export N=3\nrun() { for file in \"$@\"; do if [ -f \"$file\" ]; then cat \"$file\" | sort; fi; done; }\nrun if # ok";
    let out = captures(Sh, src);
    let of_kind = |kind| {
        out.iter()
            .filter_map(|&(word, k)| (k == kind).then_some(word))
            .collect::<Vec<_>>()
    };
    assert_eq!(of_kind("keyword"), ["export"]);
    assert_eq!(of_kind("number"), ["3"]);
    assert_eq!(
        of_kind("keyword.control"),
        ["for", "in", "do", "if", "then", "fi", "done"]
    );
    assert_eq!(of_kind("function"), ["run", "cat", "sort", "run"]);
    assert_eq!(of_kind("keyword.operator"), ["-f"]);
    assert_eq!(of_kind("variable"), ["N", "file", "file", "file"]);
    assert_eq!(of_kind("variable.special"), ["@"]);
    assert_eq!(of_kind("comment"), ["# ok"]);

    let scopes = stacks(Sh, src);
    assert!(scopes.contains(&(
        "run",
        vec![
            "source.shell",
            "meta.function.shell",
            "entity.name.function.shell"
        ]
    )));
    assert!(scopes.contains(&(
        "-f",
        vec![
            "source.shell",
            "meta.function.shell",
            "meta.function.body.shell",
            "meta.scope.if-block.shell",
            "meta.scope.logical-expression.shell",
            "keyword.operator.logical.shell"
        ]
    )));
}

#[test]
fn arguments_comments_escapes_and_single_quotes_stay_literal() {
    let src = "echo if '$A' \"\\$B $C\" word#x \\\r\n  \"$D\" # 尾";
    let out = captures(Sh, src);
    assert!(out.contains(&("if", "string")));
    assert!(out.contains(&("word#x", "string")));
    assert!(out.contains(&("# 尾", "comment")));
    assert_eq!(
        out.into_iter()
            .filter(|t| t.1 == "variable")
            .collect::<Vec<_>>(),
        [("C", "variable"), ("D", "variable")]
    );
    let scopes = stacks(Sh, src);
    let has_leaf = |word, scope| {
        scopes
            .iter()
            .any(|(s, stack)| *s == word && stack.last() == Some(&scope))
    };
    assert!(has_leaf("\\$", "constant.character.escape.shell"));
    assert!(has_leaf(
        "\\",
        "constant.character.escape.line-continuation.shell"
    ));
}

#[test]
fn subshell_case_arms_and_arithmetic_have_separate_nesting() {
    let src = "echo \"$(case $1 in a|b) printf '%s' $((i + (n * 2)));; *) echo x;; esac)\"";
    let out = captures(Bash, src);
    assert!(out.contains(&(&src[6..src.len() - 1], "embedded")));
    assert!(out.contains(&("a", "string.regex")));
    assert!(out.contains(&("*", "string.regex")));
    assert!(out.contains(&("$((", "punctuation.special")));
    assert!(out.contains(&("))", "punctuation.special")));
    assert!(out.contains(&("n", "variable")));
    assert!(out.contains(&("2", "number")));
    let scopes = stacks(Bash, src);
    let (_, two) = scopes.iter().find(|(s, _)| *s == "2").unwrap();
    assert!(two.contains(&"meta.scope.subshell"));
    assert!(two.contains(&"meta.arithmetic.shell"));
    assert_eq!(two.last(), Some(&"constant.numeric.integer.shell"));
}

#[test]
fn parameter_literals_keep_zed_words_and_split_textmate_operators() {
    let src = r#"echo "${file:-a-b/c.d,e}" "${file##*/}" "${file//a*b/new}""#;
    let out = captures(Bash, src);
    assert!(out.contains(&("a-b/c.d,e", "string")));
    assert!(out.contains(&("*/", "string.regex")));
    assert!(out.contains(&("a*b", "string.regex")));
    let scopes = stacks(Bash, src);
    let leaf = |text, kind| {
        scopes
            .iter()
            .any(|(word, path)| *word == text && path.last() == Some(&kind))
    };
    assert!(leaf("a-b", "variable.other.normal.shell"));
    for boundary in [".", ","] {
        assert!(leaf(boundary, "meta.parameter-expansion"));
    }
    for operator in ["/", "*"] {
        assert!(leaf(operator, "keyword.operator.expansion.shell"));
    }
    super::check_prefixes(Bash, r#"echo "${f:-目录/${g:-a.b},x}""#);
}

#[test]
fn make_recipe_edits_preserve_the_selected_shell_projection() {
    use lumink_scanners::makefile::Makefile;

    let src = "show:\n\t@echo \"$${path##*/}\" \"$${name:-one.two}\"";
    let out = captures(Makefile, src);
    assert!(out.contains(&("*/", "string.regex")));
    assert!(out.contains(&("one.two", "string")));
    assert!(
        stacks(Makefile, src)
            .iter()
            .any(|(text, path)| *text == "." && path.last() == Some(&"meta.parameter-expansion"))
    );
    super::check_prefixes(Makefile, src);
}

#[test]
fn case_alternatives_distinguish_globs_from_literals_and_pipes() {
    let src = r#"case $x in *.rs | t? | \* | '[*]' | [*?]) cat | sort;; *) exit;; esac"#;
    let out = captures(Sh, src);
    for word in ["*.rs", "t?", "[*?]"] {
        assert!(
            out.windows(2)
                .any(|pair| pair == [(word, "string"), (word, "string.regex")])
        );
    }
    let scopes = stacks(Sh, src);
    let words = |kind| {
        scopes
            .iter()
            .filter_map(|(text, path)| path.contains(&kind).then_some(*text))
            .collect::<Vec<_>>()
    };
    assert_eq!(words("keyword.operator.quantifier.star.shell"), ["*"]);
    assert_eq!(words("keyword.operator.quantifier.question.shell"), ["?"]);
    assert_eq!(
        words("punctuation.separator.regex.alternation.shell"),
        ["|"; 4]
    );
    assert_eq!(words("keyword.operator.pipe.shell"), ["|"]);
    assert_eq!(words("keyword.operator.pattern.case.default.shell"), ["*)"]);
}

#[test]
fn radix_numbers_enclose_the_expansions_that_supply_digits() {
    let src = "echo $((16#${hex[1]}f + 10#$n + 64#@_))";
    let out = captures(Bash, src);
    assert!(
        out.windows(2)
            .any(|pair| pair == [("16#${hex[1]}f", "number"), ("${hex[1]}", "embedded")])
    );
    assert!(out.contains(&("10#$n", "number")));
    assert!(out.contains(&("n", "variable")));
    assert!(out.contains(&("64#@_", "number")));
    assert!(stacks(Bash, src).iter().any(|(text, path)| *text == "hex"
        && path.last() == Some(&"variable.other.normal.shell")
        && !path.contains(&"constant.numeric.integer.shell")));
    super::check_prefixes(Bash, src);
}

#[test]
fn zsh_unbraced_length_requires_a_following_parameter() {
    let src = r#"print "$#tags $#* $#""#;
    let out = captures(Zsh, src);
    assert!(
        out.windows(2)
            .any(|pair| pair == [("#", "operator"), ("tags", "variable")])
    );
    assert!(
        out.windows(2)
            .any(|pair| pair == [("#", "operator"), ("*", "variable.special")])
    );
    assert_eq!(
        out.iter()
            .filter(|&&item| item == ("#", "variable.special"))
            .count(),
        1
    );
    assert!(!captures(Bash, src).contains(&("tags", "variable")));
    assert!(stacks(Zsh, "(( $#tags ))").contains(&(
        "#",
        vec![
            "source.shell",
            "meta.statement.shell",
            "meta.arithmetic.shell",
            "keyword.operator.expansion.shell"
        ]
    )));
}

#[test]
fn ksh_arithmetic_reads_complete_member_names() {
    let src = r#"(( total += stats.hits.today - .sh.level )); print "$total.txt""#;
    let out = captures(Ksh, src);
    let scopes = stacks(Ksh, src);
    for member in ["stats.hits.today", ".sh.level"] {
        assert!(out.contains(&(member, "variable")));
        assert!(
            scopes.iter().any(|(text, path)| *text == member
                && path.last() == Some(&"variable.other.normal.shell"))
        );
    }
    assert!(!out.contains(&("total.txt", "variable")));
    assert!(!captures(Bash, src).contains(&("stats.hits.today", "variable")));
    super::check_prefixes(Ksh, src);
}

#[test]
fn heredocs_are_queued_with_quoted_and_tab_stripped_delimiters() {
    let src = "cat 2>&1 <<A <<-'END'\r\nhi $name\r\nA\r\n\t$literal\r\n\tEND\r\necho ok";
    let out = captures(Bash, src);
    assert!(
        out.windows(3)
            .any(|w| w == [("2", "number"), (">&", "operator"), ("1", "number")])
    );
    assert!(out.contains(&("hi $name\r\n", "string")));
    assert!(out.contains(&("name", "variable")));
    assert!(!out.contains(&("literal", "variable")));
    assert!(out.contains(&("echo", "function")));
    let scopes = stacks(Bash, src);
    let mut expected = vec![
        "source.shell",
        "meta.statement.shell",
        "meta.statement.command.shell",
        "meta.argument.shell",
    ];
    expected.push("string.unquoted.heredoc.no-indent");
    expected.push("variable.other.normal.shell");
    assert!(scopes.contains(&("name", expected)));
    assert!(
        scopes
            .iter()
            .any(|(s, v)| *s == "\t$literal" && v.last() == Some(&"string.quoted.heredoc.indent"))
    );
    let out = captures(
        Sh,
        "cat <<E\"N\"D\n$foo\nEND\ncat <<EOF\n${broken\nEOF\nnext",
    );
    assert!(!out.contains(&("foo", "variable")));
    assert!(out.contains(&("next", "function")));
}

#[test]
fn dialects_share_the_shell_scope_but_choose_their_own_extensions() {
    let src =
        "shopt -s extglob\nsetopt globdots\n[[ $x =~ ^[0-9]+$ ]] && cat <(date)\necho ${(U)name}";
    fn builtin(lang: impl Language<Error = InvalidOutput>, src: &str, word: &str) -> bool {
        stacks(lang, src)
            .iter()
            .any(|(s, v)| *s == word && v.last() == Some(&"support.function.builtin.shell"))
    }
    assert!(
        builtin(Bash, src, "shopt") && !builtin(Zsh, src, "shopt") && !builtin(Sh, src, "shopt")
    );
    assert!(
        builtin(Zsh, src, "setopt") && !builtin(Bash, src, "setopt") && !builtin(Sh, src, "setopt")
    );
    assert!(captures(Zsh, src).contains(&("name", "variable")));
    assert!(!captures(Bash, src).contains(&("name", "variable")));
    for out in [captures(Bash, src), captures(Zsh, src)] {
        assert!(out.contains(&("^[0-9]+$", "string.regex")));
        assert!(out.contains(&("<(date)", "embedded")));
    }
    let sh = captures(Sh, src);
    assert!(!sh.contains(&("^[0-9]+$", "string.regex")));
    assert!(!sh.contains(&("<(date)", "embedded")));
}

#[test]
fn truncated_unicode_and_nested_input_keep_ranges_balanced() {
    let sample = "fn() { if [[ \"$a\" == ok ]]; then x=(一 2); cat <<-X\n\t$((42+1)) ${n:-$(echo 🙂)}\n\tX\nfi; }";
    super::check_prefixes(Bash, sample);
    for opener in ["$(echo \"", "${x:-", "$((", "{ "] {
        let source = opener.repeat(256);
        captures(Bash, &source);
        stacks(Bash, &source);
    }
}

#[test]
fn composite_arguments_and_subscripts_keep_their_word_boundaries() {
    let src = "arr[0]=file\\ name\nprintf --file=\"${arr[0]}\" -1 a\\ b";
    let out = captures(Bash, src);
    assert!(out.contains(&("file\\ name", "string")));
    assert!(out.contains(&("a\\ b", "string")));
    assert!(out.contains(&("--file=\"${arr[0]}\"", "constant")));
    assert!(
        out.windows(2)
            .any(|w| w == [("-1", "number"), ("-1", "constant")])
    );
    assert_eq!(out.iter().filter(|t| **t == ("arr", "variable")).count(), 2);
    assert_eq!(out.iter().filter(|t| **t == ("0", "number")).count(), 2);
    let scopes = stacks(Bash, src);
    assert!(scopes.contains(&(
        "\\ ",
        vec![
            "source.shell",
            "meta.expression.assignment.shell",
            "constant.character.escape.shell"
        ]
    )));
    assert!(scopes.contains(&(
        "arr",
        vec![
            "source.shell",
            "meta.statement.shell",
            "meta.statement.command.shell",
            "string.unquoted.argument.shell",
            "constant.other.option.shell",
            "string.quoted.double.shell",
            "meta.parameter-expansion",
            "variable.other.normal.shell"
        ]
    )));
}

#[test]
fn function_names_and_array_elements_use_the_selected_dialect() {
    let src = "function build-app() { local files=(foo # one\nbar); files[1]+=xyz; echo \"${files[@]}\"; }";
    let out = captures(Bash, src);
    assert!(out.contains(&("build-app", "function")));
    assert!(out.contains(&("# one", "comment")));
    assert!(out.contains(&("+=", "operator")));
    assert!(!captures(Sh, src).contains(&("+=", "operator")));
    let scopes = stacks(Bash, src);
    assert!(scopes.contains(&(
        "build-app",
        vec![
            "source.shell",
            "meta.function.shell",
            "entity.name.function.shell"
        ]
    )));
}

#[test]
fn ksh_declarations_select_the_typeset_grammar() {
    let source = "typeset -i n=42";
    assert_eq!(
        captures(Ksh, source),
        [
            ("typeset", "keyword"),
            ("-i", "string"),
            ("n", "variable"),
            ("=", "operator"),
            ("42", "number"),
        ]
    );
    let root = "source.shell";
    let stmt = "meta.statement.shell";
    let decl = "meta.expression.assignment.modified.shell";
    assert_eq!(
        stacks(Ksh, source),
        [
            (
                "typeset",
                vec![root, stmt, decl, "storage.modifier.typeset.shell"]
            ),
            (" ", vec![root, stmt, decl]),
            (
                "-i",
                vec![
                    root,
                    stmt,
                    decl,
                    "string.unquoted.argument.shell",
                    "constant.other.option.shell"
                ]
            ),
            (" ", vec![root, stmt, decl]),
            (
                "n",
                vec![root, stmt, decl, "variable.other.assignment.shell"]
            ),
            (
                "=",
                vec![root, stmt, decl, "keyword.operator.assignment.shell"]
            ),
            (
                "42",
                vec![
                    root,
                    stmt,
                    decl,
                    "constant.numeric.shell",
                    "constant.numeric.integer.shell"
                ]
            ),
        ]
    );
    for word in ["integer", "compound", "float", "nameref"] {
        let src = format!("{word} x=1");
        assert_eq!(captures(Ksh, &src)[0], (word, "keyword"));
        assert!(captures(Bash, &src).contains(&(word, "function")));
    }
}

#[test]
fn ksh_compound_members_and_shared_environment_commands() {
    let src = r#"namespace app {
        compound point=(x=1 y=(z=2))
        point.x=3
        print "${point.y.z} ${.sh.file} $file.txt"
        value="${ print -r -- "$name"; }!"
        whence -v cat
    }"#;
    let out = captures(Ksh, src);
    let words = |kind| {
        out.iter()
            .filter_map(|&(w, k)| (k == kind).then_some(w))
            .collect::<Vec<_>>()
    };
    assert_eq!(words("keyword.control"), ["namespace"]);
    assert_eq!(
        words("variable"),
        [
            "app",
            "point",
            "x",
            "y",
            "z",
            "point.x",
            "point.y.z",
            ".sh.file",
            "file",
            "value",
            "name"
        ]
    );
    assert_eq!(words("function"), ["print", "print", "whence"]);
    assert!(words("embedded").contains(&r#"${ print -r -- "$name"; }"#));
    assert!(!captures(Bash, src).contains(&("point.y.z", "variable")));
    let scopes = stacks(Ksh, src);
    for word in ["print", "whence"] {
        assert!(scopes.iter().any(
            |(s, stack)| *s == word && stack.last() == Some(&"support.function.builtin.shell")
        ));
    }
}

#[test]
fn ksh_pattern_alternatives_do_not_start_pipelines_or_close_case_arms() {
    let src = r#"case $suffix in @(txt|+(lo[g])) ) print ok;; esac
[[ "$name" == !(*.tmp|*.bak) ]] && print *.@(png|jpg)"#;
    let out = captures(Ksh, src);
    for pattern in ["@(txt|+(lo[g]))", "!(*.tmp|*.bak)", "@(png|jpg)"] {
        assert!(out.contains(&(pattern, "string.regex")));
    }
    assert_eq!(
        out.iter()
            .filter_map(|&(w, k)| (k == "function").then_some(w))
            .collect::<Vec<_>>(),
        ["print", "print"]
    );
    assert!(
        !stacks(Ksh, src)
            .iter()
            .any(|(_, stack)| stack.contains(&"keyword.operator.pipe.shell"))
    );
}

#[test]
fn ksh_redirects_keep_coprocess_and_seek_operands() {
    let src =
        "cat |&\nprint hello >&p\nread x <&p\nread y 3<#((EOF - 2))\nprint <##marker # trailing";
    let out = captures(Ksh, src);
    for operator in [">&p", "<&p", "<#", "<##"] {
        assert!(out.contains(&(operator, "operator")));
    }
    assert!(out.contains(&("EOF", "variable")));
    assert_eq!(out.iter().filter(|(_, k)| *k == "comment").count(), 1);
    assert!(out.contains(&("# trailing", "comment")));
    assert!(!captures(Bash, src).contains(&(">&p", "operator")));
}

#[test]
fn bats_test_titles_and_bodies_use_different_roles() {
    let source = "@test \"echo\" {\n  run echo \"$BATS_TEST_NAME\"\n  [ \"$status\" -eq 0 ]\n}";
    assert_eq!(
        captures(Bats, source),
        [
            ("@test", "keyword"),
            ("\"echo\"", "string"),
            ("{", "punctuation.bracket"),
            ("run", "function.builtin"),
            ("\"$BATS_TEST_NAME\"", "string"),
            ("$", "punctuation.special"),
            ("BATS_TEST_NAME", "variable.special"),
            ("[", "punctuation.bracket"),
            ("\"$status\"", "string"),
            ("$", "punctuation.special"),
            ("status", "variable.special"),
            ("-eq", "operator"),
            ("0", "number"),
            ("]", "punctuation.bracket"),
            ("}", "punctuation.bracket"),
        ]
    );
    let scopes = stacks(Bats, source);
    let root = "source.shell.bats";
    assert_eq!(scopes[0], ("@test", vec![root, "keyword.control.bats"]));
    assert!(scopes.contains(&(
        "run",
        vec![
            root,
            "meta.scope.group.shell",
            "meta.statement.shell",
            "meta.statement.command.shell",
            "support.function.bats.builtin"
        ]
    )));
    assert!(scopes.contains(&(
        "BATS_TEST_NAME",
        vec![
            root,
            "meta.scope.group.shell",
            "meta.statement.shell",
            "meta.statement.command.shell",
            "meta.argument.shell",
            "string.quoted.double.shell",
            "support.variable.bats"
        ]
    )));
    assert!(!captures(Bash, source).contains(&("@test", "keyword")));
}

#[test]
fn bats_arithmetic_preserves_status_and_its_own_delimiters() {
    assert_eq!(
        captures(Bats, "echo $((status + 1))"),
        [
            ("echo", "function.builtin"),
            ("$((", "punctuation.special"),
            ("status", "variable.special"),
            ("+", "operator"),
            ("1", "number"),
            ("))", "punctuation.bracket"),
        ]
    );
    assert!(captures(Bash, "echo $((status + 1))").contains(&("status", "variable")));
}

#[test]
fn bats_hooks_and_markers_are_contextual() {
    let source = r#"#!/usr/bin/env bats
setup_suite() { load helpers; }
my_test() { # @test
  run --separate-stderr test "$1"
  assert_output "${lines[0]}"
  echo run @test '$status'
}
# @test
@test bare words { skip; }
"#;
    let out = captures(Bats, source);
    assert_eq!(out[0], ("#!/usr/bin/env bats", "keyword.directive"));
    assert_eq!(
        out.iter().filter(|t| **t == ("@test", "keyword")).count(),
        2
    );
    assert_eq!(
        out.iter()
            .filter(|t| **t == ("run", "function.builtin"))
            .count(),
        1
    );
    for word in ["setup_suite", "load", "skip"] {
        assert!(out.contains(&(word, "function.builtin")));
    }
    assert!(out.contains(&("my_test", "function")));
    assert!(out.contains(&("1", "variable.special")));
    assert!(out.contains(&("lines", "variable.special")));
    assert!(!out.contains(&("status", "variable.special")));
    assert_eq!(
        out.iter()
            .filter(|t| **t == ("${lines[0]}", "embedded"))
            .count(),
        1
    );
    assert!(out.contains(&("bare", "string")) && out.contains(&("words", "string")));
    assert!(
        stacks(Bats, source)
            .iter()
            .any(|(s, path)| *s == "assert_output"
                && path.last() == Some(&"support.function.bats.assertions"))
    );
}

#[test]
fn transcripts_scope_only_command_input_as_code() {
    let src = "user@host:~$ echo\r\n$HOME";
    assert_eq!(
        captures(ShellSession, src),
        [
            ("$", "punctuation.special"),
            ("echo", "embedded"),
            ("echo", "string"),
            ("echo", "function"),
        ]
    );
    let session = "text.shell-session";
    assert_eq!(
        stacks(ShellSession, src),
        [
            (
                "user@host:~",
                vec![session, "entity.other.prompt-prefix.shell-session"]
            ),
            (
                "$",
                vec![session, "punctuation.separator.prompt.shell-session"]
            ),
            (" ", vec![session]),
            (
                "echo",
                vec![
                    session,
                    "source.shell",
                    "meta.statement.shell",
                    "meta.statement.command.shell",
                    "meta.statement.command.name.shell",
                    "entity.name.function.call.shell",
                    "entity.name.command.shell",
                    "support.function.builtin.shell"
                ]
            ),
            ("$HOME", vec![session, "meta.output.shell-session"]),
        ]
    );
}

#[test]
fn session_prompts_bound_unclosed_shell_strings_and_select_dialects() {
    let src = "\u{feff}(env) alice@host ~/repo ❯ echo 'broken\r\nprice: 5 > 4\r\n[me@host home]# pwd\n% setopt\nksh-93$ print OK\nbash-5.2$ shopt\nfoo $ here\n$HOME";
    let out = captures(ShellSession, src);
    assert!(out.contains(&("'broken", "string")));
    assert_eq!(
        out.iter()
            .filter_map(|&(w, k)| (k == "function").then_some(w))
            .collect::<Vec<_>>(),
        ["echo", "pwd", "setopt", "print", "shopt"]
    );
    let scopes = stacks(ShellSession, src);
    for word in ["setopt", "print", "shopt"] {
        assert!(
            scopes
                .iter()
                .any(|(s, path)| *s == word
                    && path.last() == Some(&"support.function.builtin.shell"))
        );
    }
    for text in ["price: 5 > 4", "foo $ here", "$HOME"] {
        assert!(scopes.contains(&(
            text,
            vec!["text.shell-session", "meta.output.shell-session"]
        )));
    }
}

#[test]
fn extended_shell_inputs_recover_at_each_character_boundary() {
    super::check_prefixes(
        Ksh,
        "compound p=(a=(field='🍊'))\r\nv=${ print \"${p.a.field}\"; }",
    );
    super::check_prefixes(
        Bats,
        "@test \"試 $1\" { run echo \"${BATS_TEST_NAME}\"; }\nfoo() { #@test\r\n}",
    );
    super::check_prefixes(
        ShellSession,
        "(venv) user@机:~ ❯ echo '👋'\r\n$any\n# printf \"$x\"",
    );
    fn deep(lang: impl Language<Error = InvalidOutput> + Copy, opener: &str) {
        let src = opener.repeat(256);
        captures(lang, &src);
        stacks(lang, &src);
    }
    deep(Ksh, "p=(");
    deep(Ksh, "${ print ");
    deep(Bats, "@test a { ");
}
