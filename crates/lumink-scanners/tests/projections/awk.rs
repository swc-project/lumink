use super::{captures, stacks};
use lumink_scanners::awk::Awk;

const ROOT: &str = "source.awk";

fn words<'a>(tokens: &[(&'a str, &str)], kind: &str) -> Vec<&'a str> {
    tokens
        .iter()
        .filter_map(|&(word, name)| (name == kind).then_some(word))
        .collect()
}

#[test]
fn action_braces_do_not_hide_the_next_pattern_or_its_field_captures() {
    let source = r#"BEGIN { FS="," } /start/,/stop/ { print $2, $NF }"#;
    assert_eq!(
        captures(Awk, source),
        [
            ("BEGIN", "namespace"),
            ("FS", "variable"),
            ("=", "operator"),
            (r#"",""#, "string"),
            ("/start/,/stop/", "namespace"),
            ("/start/", "regexp"),
            ("/stop/", "regexp"),
            ("print", "keyword"),
            ("$2", "variable"),
            ("2", "number"),
            ("2", "variable"),
            ("$NF", "variable"),
            ("NF", "variable"),
            ("NF", "variable"),
        ]
    );
}

#[test]
fn regexp_and_field_division_have_distinct_textmate_paths() {
    assert_eq!(
        stacks(Awk, "/foo/ { print $1 / 2 }"),
        [
            ("/", vec![ROOT, "punctuation.definition.regex.begin.awk"]),
            ("foo", vec![ROOT, "string.regexp"]),
            ("/", vec![ROOT, "punctuation.definition.regex.end.awk"]),
            (" { ", vec![ROOT]),
            ("print", vec![ROOT, "keyword.other.command.awk"]),
            (" ", vec![ROOT]),
            ("$1", vec![ROOT, "variable.language.awk"]),
            (" ", vec![ROOT]),
            ("/", vec![ROOT, "keyword.operator.arithmetic.awk"]),
            (" ", vec![ROOT]),
            ("2", vec![ROOT, "constant.numeric.awk"]),
            (" }", vec![ROOT]),
        ]
    );
}

#[test]
fn strings_preserve_quotes_escapes_and_comment_markers() {
    let quote = "string.quoted.double.awk";
    let source = r#"BEGIN { FS="名#\t" } # 👋"#;
    assert_eq!(
        stacks(Awk, source),
        [
            ("BEGIN", vec![ROOT, "constant.language.awk"]),
            (" { ", vec![ROOT]),
            ("FS", vec![ROOT, "variable.language.awk"]),
            ("=", vec![ROOT, "keyword.operator.assignment.awk"]),
            (
                "\"",
                vec![ROOT, quote, "punctuation.definition.string.begin.awk"]
            ),
            ("名#", vec![ROOT, quote]),
            ("\\t", vec![ROOT, quote, "constant.character.escape.awk"]),
            (
                "\"",
                vec![ROOT, quote, "punctuation.definition.string.end.awk"]
            ),
            (" } ", vec![ROOT]),
            ("# 👋", vec![ROOT, "comment.line.number-sign.awk"]),
        ]
    );
}

#[test]
fn calls_and_definitions_add_to_the_identifier_capture() {
    let source = "function sum(a,b) { return int(a+b) }";
    assert_eq!(
        captures(Awk, source),
        [
            ("function", "keyword"),
            ("sum", "variable"),
            ("sum", "function"),
            ("a", "variable"),
            ("b", "variable"),
            ("return", "keyword"),
            ("int", "variable"),
            ("int", "function"),
            ("a", "variable"),
            ("+", "operator"),
            ("b", "variable"),
        ]
    );
    let runs = stacks(Awk, source);
    for (text, scope) in [
        ("sum", "entity.name.function.awk"),
        ("(", "punctuation.definition.parameters.begin.awk"),
        ("b", "variable.parameter.function.awk"),
        (")", "punctuation.definition.parameters.end.awk"),
        ("int", "support.function.awk"),
        ("(", "meta.brace.round.awk"),
    ] {
        assert!(runs.contains(&(text, vec![ROOT, scope])));
    }
}

#[test]
fn computed_fields_stop_before_postfix_updates_and_division() {
    let source = "{ print $(NF-1), $i++ / 2, $a[3] }";
    assert_eq!(
        captures(Awk, source),
        [
            ("print", "keyword"),
            ("$(NF-1)", "variable"),
            ("(NF-1)", "variable"),
            ("NF", "variable"),
            ("-", "operator"),
            ("1", "number"),
            ("$i", "variable"),
            ("i", "variable"),
            ("i", "variable"),
            ("++", "operator"),
            ("/", "operator"),
            ("2", "number"),
            ("$a[3]", "variable"),
            ("a[3]", "variable"),
            ("a", "variable"),
            ("3", "number"),
        ]
    );
}

#[test]
fn slash_context_follows_values_and_control_headers() {
    let source = r#"
    $2 ~ /a\/b[/]c/ && !/^#/ {
        x = @/[[:digit:]/]+/
        if (x) /ok/
        n = gsub(//, "-", s)
        n /= 3
        print n++ / 2, (n + 1) / 3, a[i] / 4, $NF / 5, f(x) / 6
    }"#;
    let tokens = captures(Awk, source);
    assert_eq!(
        words(&tokens, "regexp"),
        [r#"/a\/b[/]c/"#, "/^#/", "/[[:digit:]/]+/", "/ok/", "//"]
    );
    assert_eq!(
        words(&tokens, "operator"),
        [
            "~", "&&", "!", "=", "=", "/=", "++", "/", "+", "/", "/", "/", "/"
        ]
    );
    let runs = stacks(Awk, source);
    assert!(runs.contains(&("[[:digit:]/]+", vec![ROOT, "string.regexp"])));
    assert!(runs.contains(&("/=", vec![ROOT, "keyword.operator.assignment.awk"])));
}

#[test]
fn gawk_directives_special_patterns_and_builtins() {
    let source = r#"@include "lib.awk"
@namespace "log"
BEGINFILE { n = lib::count(ARGIND); print gensub(/x/, "y", "g", $0) }
ENDFILE { print FNR, PROCINFO["version"]; nextfile }"#;
    let tokens = captures(Awk, source);
    assert_eq!(
        words(&tokens, "namespace"),
        ["@include", "@namespace", "BEGINFILE", "lib", "ENDFILE"]
    );
    assert_eq!(words(&tokens, "operator"), ["=", "::"]);
    let runs = stacks(Awk, source);
    for (text, scope) in [
        ("BEGINFILE", "constant.language.awk"),
        ("ARGIND", "variable.language.gawk"),
        ("gensub", "support.function.gawk"),
        ("FNR", "variable.language.nawk"),
        ("PROCINFO", "variable.language.gawk"),
        ("nextfile", "keyword.other.command.bell-awk"),
    ] {
        assert!(runs.contains(&(text, vec![ROOT, scope])));
    }
}

#[test]
fn getline_includes_its_input_and_keeps_output_redirection_separate() {
    let source = "END { while ((getline row < file) > 0) print row >> out }";
    assert_eq!(
        captures(Awk, source),
        [
            ("END", "namespace"),
            ("while", "keyword"),
            ("getline row < file", "keyword"),
            ("row", "variable"),
            ("file", "variable"),
            (">", "operator"),
            ("0", "number"),
            ("print", "keyword"),
            ("row", "variable"),
            (">>", "operator"),
            ("out", "variable"),
        ]
    );
    let source = r#"{ "sort" |& getline row; for (k in a) if (k in b) print a[k] | "head" }"#;
    let tokens = captures(Awk, source);
    assert_eq!(
        words(&tokens, "keyword"),
        ["getline row", "for", "in", "if", "in", "print"]
    );
    assert_eq!(words(&tokens, "operator"), ["in", "|"]);
}

#[test]
fn switch_labels_and_conditional_expressions_use_different_colons() {
    let source = r#"{ switch (key) { case @/ok/: print x ? 1 : 0; break; default: next } }"#;
    let tokens = captures(Awk, source);
    assert_eq!(
        words(&tokens, "keyword"),
        ["switch", "case", "print", "break", "default", "next"]
    );
    assert_eq!(words(&tokens, "regexp"), ["/ok/"]);
    assert_eq!(words(&tokens, "operator"), ["?", ":"]);
    let runs = stacks(Awk, source);
    assert_eq!(
        runs.iter()
            .filter(|(_, scopes)| scopes.last() == Some(&"keyword.operator.trinary.awk"))
            .count(),
        2
    );
}

#[test]
fn numeric_literals_keep_fractional_and_exponent_boundaries() {
    let source = "{ print 0xF1, 1.e2, .25, 4E-3, 12_name }";
    let tokens = captures(Awk, source);
    assert_eq!(
        words(&tokens, "number"),
        ["0xF1", "1.e2", ".25", "4E-3", "12"]
    );
    assert_eq!(words(&tokens, "variable"), ["_name"]);
}

#[test]
fn incomplete_literals_recover_at_newlines_and_groups_at_eof() {
    let source = "NR > 0 &&\r\n/名/ { x = \"a\\\r\nb\"; print x \\\r\n/ 2; print \"unfinished\r\n/again\r\n} END { print $(i";
    let tokens = captures(Awk, source);
    assert_eq!(words(&tokens, "namespace"), ["NR > 0 &&\r\n/名/", "END"]);
    assert_eq!(words(&tokens, "string"), ["\"a\\\r\nb\"", "\"unfinished"]);
    assert_eq!(words(&tokens, "regexp"), ["/名/", "/again"]);
    assert_eq!(words(&tokens, "operator"), [">", "&&", "=", "/"]);
    assert!(tokens.ends_with(&[("$(i", "variable"), ("(i", "variable"), ("i", "variable")]));
    stacks(Awk, source);
}
