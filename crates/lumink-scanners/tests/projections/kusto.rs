use super::{captures, stacks};
use lumink_scanners::kusto::Kusto;

const ROOT: &str = "source.kusto";
const QUERY: &str = "keyword.operator.special.kusto";
const WORD: &str = "keyword.operator.kusto";
const OTHER: &str = "keyword.other.kusto";

#[test]
fn a_pipeline_keeps_tabular_operators_separate_from_aggregate_calls() {
    let text = "let cutoff = ago(1h); // UTC\r\nT | where t > cutoff | summarize n=count() by City";
    assert_eq!(
        captures(Kusto, text),
        [
            ("let", "keyword"),
            ("cutoff", "variable"),
            ("=", "operator"),
            ("ago", "function.call"),
            ("(", "punctuation.bracket"),
            ("1h", "number"),
            (")", "punctuation.bracket"),
            (";", "punctuation.delimiter"),
            ("// UTC", "comment"),
            ("T", "namespace"),
            ("|", "operator"),
            ("where", "keyword"),
            ("t", "variable"),
            (">", "operator"),
            ("cutoff", "variable"),
            ("|", "operator"),
            ("summarize", "keyword"),
            ("n", "property"),
            ("=", "operator"),
            ("count", "function.call"),
            ("(", "punctuation.bracket"),
            (")", "punctuation.bracket"),
            ("by", "keyword"),
            ("City", "variable"),
        ]
    );
    assert_eq!(
        stacks(Kusto, text),
        [
            ("let", vec![ROOT, "keyword.control.kusto"]),
            (" cutoff = ", vec![ROOT]),
            ("ago", vec![ROOT, "support.function"]),
            ("(", vec![ROOT]),
            ("1", vec![ROOT, "constant.numeric"]),
            ("h", vec![ROOT, "variable.language"]),
            ("); ", vec![ROOT]),
            ("// UTC", vec![ROOT, "comment.line"]),
            ("T | ", vec![ROOT]),
            ("where", vec![ROOT, QUERY]),
            (" t > cutoff | ", vec![ROOT]),
            ("summarize", vec![ROOT, QUERY]),
            (" n=", vec![ROOT]),
            ("count", vec![ROOT, "support.function"]),
            ("() ", vec![ROOT]),
            ("by", vec![ROOT, "keyword.operator.word"]),
            (" City", vec![ROOT]),
        ]
    );
    assert_eq!(
        stacks(Kusto, "T | // next\ncount"),
        [
            ("T | ", vec![ROOT]),
            ("// next", vec![ROOT, "comment.line"]),
            ("count", vec![ROOT, QUERY]),
        ]
    );
}

#[test]
fn join_flavors_and_sides_survive_nested_tables() {
    let text = "T | join kind=inner (U) on $left.id == $right.id | project-away extra";
    assert_eq!(
        stacks(Kusto, text),
        [
            ("T | ", vec![ROOT]),
            ("join", vec![ROOT, QUERY]),
            (" ", vec![ROOT]),
            ("kind", vec![ROOT, WORD]),
            ("=", vec![ROOT]),
            ("inner", vec![ROOT, OTHER]),
            (" (U) ", vec![ROOT]),
            ("on", vec![ROOT, WORD]),
            (" ", vec![ROOT]),
            ("$left", vec![ROOT, OTHER]),
            (".id == ", vec![ROOT]),
            ("$right", vec![ROOT, OTHER]),
            (".id | ", vec![ROOT]),
            ("project-away", vec![ROOT, QUERY]),
            (" extra", vec![ROOT]),
        ]
    );
    let names = captures(Kusto, text);
    assert!(names.contains(&("U", "namespace")));
    assert!(names.contains(&("extra", "property")));
}

#[test]
fn projection_lists_respect_argument_depth_and_subtraction() {
    assert_eq!(
        captures(
            Kusto,
            "T | project a-b, f(x,y), z, data.where | mv-expand z"
        ),
        [
            ("T", "namespace"),
            ("|", "operator"),
            ("project", "keyword"),
            ("a", "variable"),
            ("-", "operator"),
            ("b", "variable"),
            (",", "punctuation.delimiter"),
            ("f", "function.call"),
            ("(", "punctuation.bracket"),
            ("x", "variable"),
            (",", "punctuation.delimiter"),
            ("y", "variable"),
            (")", "punctuation.bracket"),
            (",", "punctuation.delimiter"),
            ("z", "property"),
            (",", "punctuation.delimiter"),
            ("data", "variable"),
            (".", "punctuation.delimiter"),
            ("where", "property"),
            ("|", "operator"),
            ("mv-expand", "keyword"),
            ("z", "variable"),
        ]
    );
}

#[test]
fn dynamic_bags_and_function_bodies_are_not_client_parameters() {
    let text = r#"print x=dynamic({"n":[1,true,null]}), p={filterName[-1]}"#;
    assert_eq!(
        stacks(Kusto, text),
        [
            ("print", vec![ROOT, QUERY]),
            (" x=", vec![ROOT]),
            ("dynamic", vec![ROOT, "storage.type"]),
            ("({", vec![ROOT]),
            ("\"n\"", vec![ROOT, "string.quoted.double"]),
            (":[", vec![ROOT]),
            ("1", vec![ROOT, "constant.numeric"]),
            (",", vec![ROOT]),
            ("true", vec![ROOT, "constant.language"]),
            (",", vec![ROOT]),
            ("null", vec![ROOT, "constant.language"]),
            ("]}), p=", vec![ROOT]),
            ("{filterName[-1]}", vec![ROOT, "string.variable"]),
        ]
    );
    let names = captures(Kusto, text);
    assert!(names.contains(&("null", "constant.builtin")));
    assert!(names.contains(&("{filterName[-1]}", "variable.parameter")));
    assert_eq!(
        captures(Kusto, "let f = (x:long) {x}; print f(1)"),
        [
            ("let", "keyword"),
            ("f", "function"),
            ("=", "operator"),
            ("(", "punctuation.bracket"),
            ("x", "variable.parameter"),
            (":", "punctuation.delimiter"),
            ("long", "type"),
            (")", "punctuation.bracket"),
            ("{", "punctuation.bracket"),
            ("x", "variable"),
            ("}", "punctuation.bracket"),
            (";", "punctuation.delimiter"),
            ("print", "keyword"),
            ("f", "function.call"),
            ("(", "punctuation.bracket"),
            ("1", "number"),
            (")", "punctuation.bracket"),
        ]
    );
}

#[test]
fn literal_values_have_distinct_editor_boundaries() {
    assert_eq!(
        captures(
            Kusto,
            "print datetime(2025-11-04), timespan(1.02:03:04), typeof(string), bool(null), 2.5ms, 3dayAvg"
        ),
        [
            ("print", "keyword"),
            ("datetime(2025-11-04)", "string.special"),
            (",", "punctuation.delimiter"),
            ("timespan(1.02:03:04)", "number"),
            (",", "punctuation.delimiter"),
            ("typeof(string)", "type"),
            (",", "punctuation.delimiter"),
            ("bool(null)", "boolean"),
            (",", "punctuation.delimiter"),
            ("2.5ms", "number"),
            (",", "punctuation.delimiter"),
            ("3dayAvg", "variable"),
        ]
    );
    assert_eq!(
        stacks(Kusto, "datetime(2025-11-04), 2.5ms"),
        [
            ("datetime", vec![ROOT, "storage.type"]),
            ("(", vec![ROOT]),
            ("2025", vec![ROOT, "constant.numeric"]),
            ("-", vec![ROOT]),
            ("11", vec![ROOT, "constant.numeric"]),
            ("-", vec![ROOT]),
            ("04", vec![ROOT, "constant.numeric"]),
            ("), ", vec![ROOT]),
            ("2.5", vec![ROOT, "constant.numeric"]),
            ("ms", vec![ROOT, "variable.language"]),
        ]
    );
    let guid = "4215ed48-d3f5-4bb6-82a0-cba92a6d0d4f";
    let wrapped = format!("guid({guid})");
    let source = format!("print {guid},{wrapped}");
    assert_eq!(
        captures(Kusto, &source),
        [
            ("print", "keyword"),
            (guid, "constant"),
            (",", "punctuation.delimiter"),
            (wrapped.as_str(), "constant"),
        ]
    );
}

#[test]
fn string_predicates_preserve_full_comparison_operators() {
    let text = r#"T | where key !has_cs "v" and x !in~ (1) or s matches regex @"\w+""b""""#;
    let ops: Vec<_> = captures(Kusto, text)
        .into_iter()
        .filter_map(|(s, name)| (name == "operator").then_some(s))
        .collect();
    assert_eq!(ops, ["|", "!has_cs", "and", "!in~", "or", "matches regex"]);
    assert_eq!(
        stacks(Kusto, "a matches regex 'b'"),
        [
            ("a ", vec![ROOT]),
            ("matches", vec![ROOT, WORD]),
            (" ", vec![ROOT]),
            ("regex", vec![ROOT, WORD]),
            (" ", vec![ROOT]),
            ("'b'", vec![ROOT, "string.quoted.single"]),
        ]
    );
}

#[test]
fn multiline_and_verbatim_strings_own_fake_pipes_and_comments() {
    let text = "print @\"a\"\"b\", H'z\\'x', h@\"x\\\", ```line\r\n二//``` | count";
    assert_eq!(
        captures(Kusto, text),
        [
            ("print", "keyword"),
            ("@\"a\"\"b\"", "string"),
            (",", "punctuation.delimiter"),
            ("H'z\\'x'", "string"),
            (",", "punctuation.delimiter"),
            ("h@\"x\\\"", "string"),
            (",", "punctuation.delimiter"),
            ("```line\r\n二//```", "string"),
            ("|", "operator"),
            ("count", "keyword"),
        ]
    );
    assert_eq!(
        stacks(Kusto, "~~~a | b\r\n名~~~"),
        [
            ("~~~a | b", vec![ROOT, "string.quoted.double"]),
            ("名~~~", vec![ROOT, "string.quoted.double"]),
        ]
    );
}

#[test]
fn management_prefix_and_unfinished_lines_recover() {
    let text = ".create-or-alter function F() { print 1 }";
    assert_eq!(
        captures(Kusto, text)[0],
        ("create-or-alter", "keyword.directive")
    );
    assert_eq!(
        stacks(Kusto, text)[0],
        (".create-or-alter", vec![ROOT, "keyword.control.kusto"])
    );
    let malformed = "print @\"界\r\n| where t > datetime(2025\r\n| count";
    assert_eq!(
        captures(Kusto, malformed),
        [
            ("print", "keyword"),
            ("@\"界", "string"),
            ("|", "operator"),
            ("where", "keyword"),
            ("t", "variable"),
            (">", "operator"),
            ("datetime(2025", "string.special"),
            ("|", "operator"),
            ("count", "keyword"),
        ]
    );
}
