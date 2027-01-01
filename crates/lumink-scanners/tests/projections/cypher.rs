use super::{captures, stacks};
use lumink_scanners::cypher::Cypher;

const ROOT: &str = "source.cypher";
const OP: &str = "keyword.operator";
const CLASS: &str = "entity.name.class";

#[test]
fn graph_patterns_precede_their_nested_captures() {
    let source = "MATCH (p:Person)-[r:KNOWS]->(q) RETURN p.id;";
    assert_eq!(
        captures(Cypher, source),
        [
            ("MATCH", "keyword"),
            ("(p:Person)", "constant"),
            ("(", "punctuation.bracket"),
            ("p", "type"),
            (":", "punctuation.delimiter"),
            (")", "punctuation.bracket"),
            ("-[r:KNOWS]->", "constant"),
            ("-", "operator"),
            ("[", "punctuation.bracket"),
            ("r", "type"),
            (":", "punctuation.delimiter"),
            ("]", "punctuation.bracket"),
            ("-", "operator"),
            (">", "operator"),
            ("(q)", "constant"),
            ("(", "punctuation.bracket"),
            ("q", "type"),
            (")", "punctuation.bracket"),
            ("RETURN", "keyword.return"),
            ("p", "type"),
            (".", "punctuation.delimiter"),
            (";", "punctuation.delimiter"),
        ]
    );
}

#[test]
fn a_map_does_not_hide_the_next_relationship_or_node_label() {
    // Neo4j's TextMate lookbehind rejects every label after '{' on the
    // same line. Only the map entry uses a key/value separator.
    let source = "MATCH (n:A {key:$k})-[:R]->(m:B)";
    assert_eq!(
        stacks(Cypher, source),
        [
            ("MATCH", vec![ROOT, "keyword"]),
            (" (", vec![ROOT]),
            ("n", vec![ROOT, "variable"]),
            (":", vec![ROOT, OP]),
            ("A", vec![ROOT, CLASS]),
            (" {", vec![ROOT]),
            ("key", vec![ROOT, "variable.property"]),
            (":", vec![ROOT, OP]),
            ("$", vec![ROOT, "entity.name.namespace"]),
            ("k", vec![ROOT, "variable"]),
            ("})", vec![ROOT]),
            ("-", vec![ROOT, OP]),
            ("[", vec![ROOT]),
            (":", vec![ROOT, OP]),
            ("R", vec![ROOT, CLASS]),
            ("]", vec![ROOT]),
            ("-", vec![ROOT, OP]),
            (">", vec![ROOT, OP]),
            ("(", vec![ROOT]),
            ("m", vec![ROOT, "variable"]),
            (":", vec![ROOT, OP]),
            ("B", vec![ROOT, CLASS]),
            (")", vec![ROOT]),
        ]
    );
}

#[test]
fn escaped_names_and_unicode_arrows_keep_original_byte_ranges() {
    let source = "optional MATCH path = (`名``a`:`Tag name`)〈—[:A|B*1..3]—(b) WHERE (b.x > 4)";
    let zed = captures(Cypher, source);
    let patterns = zed
        .iter()
        .filter(|(_, name)| *name == "constant")
        .map(|&(s, _)| s)
        .collect::<Vec<_>>();
    assert_eq!(patterns, ["(`名``a`:`Tag name`)", "〈—[:A|B*1..3]—", "(b)"]);
    assert!(zed.contains(&("`名``a`", "type")));
    let runs = stacks(Cypher, source);
    for name in ["`Tag name`", "A", "B"] {
        assert!(runs.contains(&(name, vec![ROOT, CLASS])));
    }
    for component in ["〈", "—", "|", "*", ".."] {
        assert!(runs.contains(&(component, vec![ROOT, OP])));
    }
    for number in ["1", "3", "4"] {
        assert!(runs.contains(&(number, vec![ROOT, "constant.numeric"])));
    }
    assert!(runs.contains(&("WHERE", vec![ROOT, "keyword"])));
    assert!(runs.contains(&("x", vec![ROOT, "variable.property"])));
}

#[test]
fn properties_labels_and_variables_override_keyword_spelling() {
    let source =
        "MATCH (user:User&!Admin) WHERE user IS NOT NULL RETURN user.return, user.`a.b` AS name";
    let runs = stacks(Cypher, source);
    assert_eq!(runs.iter().filter(|(s, _)| *s == "user").count(), 4);
    for (s, scopes) in runs {
        match s {
            "user" | "name" => assert_eq!(scopes, [ROOT, "variable"]),
            "return" | "`a.b`" => assert_eq!(scopes, [ROOT, "variable.property"]),
            "User" | "Admin" => assert_eq!(scopes, [ROOT, CLASS]),
            "NOT" | "NULL" => assert_eq!(scopes, [ROOT, "keyword"]),
            _ => {}
        }
    }
    let zed = captures(Cypher, source);
    assert!(zed.contains(&("NOT", "operator")));
    assert!(zed.contains(&("NULL", "constant")));
    assert!(!zed.contains(&("return", "keyword.return")));
}

#[test]
fn callable_scope_includes_the_namespace_and_opening_bracket() {
    let source = "CALL db.labels() YIELD label RETURN count(label) AS n";
    assert_eq!(
        stacks(Cypher, source),
        [
            ("CALL", vec![ROOT, "keyword"]),
            (" ", vec![ROOT]),
            ("db.labels(", vec![ROOT, "entity.name.function"]),
            (") ", vec![ROOT]),
            ("YIELD", vec![ROOT, "keyword"]),
            (" ", vec![ROOT]),
            ("label", vec![ROOT, "variable"]),
            (" ", vec![ROOT]),
            ("RETURN", vec![ROOT, "keyword"]),
            (" ", vec![ROOT]),
            ("count(", vec![ROOT, "entity.name.function"]),
            ("label", vec![ROOT, "variable"]),
            (") ", vec![ROOT]),
            ("AS", vec![ROOT, "keyword"]),
            (" ", vec![ROOT]),
            ("n", vec![ROOT, "variable"])
        ]
    );
    let zed = captures(Cypher, source);
    assert_eq!(
        zed[1..4],
        [
            ("db", "type"),
            (".", "punctuation.delimiter"),
            ("(", "punctuation.bracket")
        ]
    );
}

#[test]
fn all_predicate_keeps_the_callable_scope_but_has_a_keyword_capture() {
    let source = "RETURN AlL (x IN xs WHERE x > 0), util.all(xs)";
    let zed = captures(Cypher, source);
    assert_eq!(
        zed[1..3],
        [("AlL", "keyword"), ("(", "punctuation.bracket")]
    );
    assert!(!zed.contains(&("all", "keyword")));
    assert!(!captures(Cypher, "CALL all()").contains(&("all", "keyword")));
    let runs = stacks(Cypher, source);
    for call in ["AlL (", "util.all("] {
        assert!(runs.contains(&(call, vec![ROOT, "entity.name.function"])));
    }
}

#[test]
fn nested_maps_and_subqueries_restore_their_own_context() {
    let source = "CALL { MATCH (p:Person) WHERE p:Member RETURN p } \
                  WITH {n: p { .x, tag: {k: $param} }, active: true} AS m RETURN m.n";
    let runs = stacks(Cypher, source);
    let names = |scope| {
        runs.iter()
            .filter(|(_, stack)| stack.last() == Some(&scope))
            .map(|&(s, _)| s)
            .collect::<Vec<_>>()
    };
    assert_eq!(names(CLASS), ["Person", "Member"]);
    assert_eq!(
        names("variable.property"),
        ["n", "x", "tag", "k", "active", "n"]
    );
    assert_eq!(names("entity.name.namespace"), ["$"]);
    assert!(captures(Cypher, source).contains(&("true", "boolean")));
}

#[test]
fn escapes_are_children_of_strings_and_dollar_names_are_separate() {
    let source = r#"RETURN 'a\nb', "c\u0020", $0, $`arg name`"#;
    let single = "string.quoted.single";
    let double = "string.quoted.double";
    let escape = "constant.character.escape";
    assert_eq!(
        captures(Cypher, source),
        [
            ("RETURN", "keyword.return"),
            (r"'a\nb'", "string"),
            (r"\n", "string.escape"),
            (",", "punctuation.delimiter"),
            (r#""c\u0020""#, "string"),
            (r"\u0020", "string.escape"),
            (",", "punctuation.delimiter"),
            (",", "punctuation.delimiter")
        ]
    );
    assert_eq!(
        stacks(Cypher, source),
        [
            ("RETURN", vec![ROOT, "keyword"]),
            (" ", vec![ROOT]),
            ("'a", vec![ROOT, single]),
            (r"\n", vec![ROOT, single, escape]),
            ("b'", vec![ROOT, single]),
            (", ", vec![ROOT]),
            ("\"c", vec![ROOT, double]),
            (r"\u0020", vec![ROOT, double, escape]),
            ("\"", vec![ROOT, double]),
            (", ", vec![ROOT]),
            ("$", vec![ROOT, "entity.name.namespace"]),
            ("0", vec![ROOT, "variable"]),
            (", ", vec![ROOT]),
            ("$", vec![ROOT, "entity.name.namespace"]),
            ("`arg name`", vec![ROOT, "variable"])
        ]
    );
}

#[test]
fn parenthesized_expressions_and_comments_do_not_open_patterns() {
    assert_eq!(
        captures(
            Cypher,
            "// x\r\nReTuRn (n + 0x2a) / ($d), false, .25e-2 /* open"
        ),
        [
            ("// x", "comment"),
            ("ReTuRn", "keyword.return"),
            ("(", "punctuation.bracket"),
            ("n", "type"),
            ("+", "operator"),
            ("0x2a", "number"),
            (")", "punctuation.bracket"),
            ("/", "operator"),
            ("(", "punctuation.bracket"),
            (")", "punctuation.bracket"),
            (",", "punctuation.delimiter"),
            ("false", "boolean"),
            (",", "punctuation.delimiter"),
            (".25e-2", "number"),
            ("/* open", "comment"),
        ]
    );
}

#[test]
fn malformed_groups_recover_before_the_next_statement() {
    let source = "MATCH (n)-[r:Broken {key: [1,2; RETURN n.value";
    let zed = captures(Cypher, source);
    assert!(zed.contains(&("-[r:Broken {key: [1,2", "constant")));
    assert!(zed.contains(&("RETURN", "keyword.return")));
    assert!(stacks(Cypher, source).contains(&("value", vec![ROOT, "variable.property"])));
    let nested = format!("RETURN {}1{}", "f(".repeat(2048), ")".repeat(2048));
    assert!(captures(Cypher, &nested).contains(&("1", "number")));
    assert!(stacks(Cypher, &nested).contains(&("1", vec![ROOT, "constant.numeric"])));
}
