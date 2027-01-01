use super::{captures, stacks};
use lumink_core::{InvalidOutput, Language};
use lumink_scanners::{apex::Apex, java::Java};

const METHOD: &str = "class Foo { int add(int n) { return n + other.add(n); } }";

#[test]
fn java_keeps_every_identifier_capture_in_query_order() {
    assert_eq!(
        captures(Java, METHOD),
        [
            ("class", "keyword"),
            ("Foo", "variable"),
            ("Foo", "type"),
            ("{", "punctuation.bracket"),
            ("int", "type"),
            ("add", "variable"),
            ("add", "function"),
            ("(", "punctuation.bracket"),
            ("int", "type"),
            ("n", "variable"),
            ("n", "variable"),
            (")", "punctuation.bracket"),
            ("{", "punctuation.bracket"),
            ("return", "keyword"),
            ("n", "variable"),
            ("+", "operator"),
            ("other", "variable"),
            (".", "punctuation.delimiter"),
            ("add", "variable"),
            ("add", "function"),
            ("(", "punctuation.bracket"),
            ("n", "variable"),
            (")", "punctuation.bracket"),
            (";", "punctuation.delimiter"),
            ("}", "punctuation.bracket"),
            ("}", "punctuation.bracket"),
        ]
    );
}

#[test]
fn method_name_uses_the_same_leaf_under_distinct_parents() {
    let runs = stacks(Java, METHOD);
    let selected = runs
        .iter()
        .filter(|(text, _)| matches!(*text, "add" | "." | "}"))
        .cloned()
        .collect::<Vec<_>>();
    let root = "source.java";
    let class = "meta.class.java";
    let body = "meta.class.body.java";
    let method = "meta.method.java";
    let code = "meta.method.body.java";
    let call = "meta.method-call.java";
    let function = "entity.name.function.java";
    assert_eq!(
        selected,
        [
            (
                "add",
                vec![
                    root,
                    class,
                    body,
                    method,
                    "meta.method.identifier.java",
                    function
                ]
            ),
            (
                ".",
                vec![
                    root,
                    class,
                    body,
                    method,
                    code,
                    call,
                    "punctuation.separator.period.java"
                ]
            ),
            ("add", vec![root, class, body, method, code, call, function]),
            (
                "}",
                vec![
                    root,
                    class,
                    body,
                    method,
                    "punctuation.section.method.end.bracket.curly.java"
                ]
            ),
            (
                "}",
                vec![
                    root,
                    class,
                    "punctuation.section.class.end.bracket.curly.java"
                ]
            ),
        ]
    );
}

#[test]
fn java_type_parameters_and_contextual_words_do_not_consume_operators_or_members() {
    let source = "sealed interface Shape permits Point {}\nrecord Point(int x) implements Shape {\n\
        static <T> T pick(T item) { return item; }\n\
        void use() { var record = list.record(); int when = n >> 2; }\n}";
    let roles: Vec<_> = captures(Java, source)
        .into_iter()
        .filter(|(text, _)| {
            matches!(
                *text,
                "sealed" | "permits" | "record" | "var" | "when" | ">>" | "<" | ">" | "pick"
            )
        })
        .collect();
    assert_eq!(
        roles,
        [
            ("sealed", "keyword"),
            ("permits", "keyword"),
            ("record", "keyword"),
            ("<", "operator"),
            ("<", "punctuation.bracket"),
            (">", "operator"),
            (">", "punctuation.bracket"),
            ("pick", "variable"),
            ("pick", "function"),
            ("var", "type"),
            ("var", "type"),
            ("record", "variable"),
            ("record", "variable"),
            ("record", "function"),
            ("when", "variable"),
            (">>", "operator"),
        ]
    );
    assert!(stacks(Java, source).contains(&(
        " x",
        vec![
            "source.java",
            "meta.record.java",
            "meta.record.header.java",
            "meta.record.parameters.java"
        ]
    )));
}

#[test]
fn text_blocks_keep_escapes_inside_the_string_and_comments_outside() {
    let block = "\"\"\"\r\n你好\\n \\\"\"\" //still text\r\n\"\"\"";
    let source = format!("{block}; /** @param x value */ 0x1.fp-2F 1_000L 0b101 077");
    assert_eq!(
        captures(Java, &source),
        [
            (block, "string"),
            ("\\n", "string.escape"),
            ("\\\"", "string.escape"),
            (";", "punctuation.delimiter"),
            ("/** @param x value */", "comment"),
            ("/** @param x value */", "comment.doc"),
            ("0x1.fp-2F", "number"),
            ("1_000L", "number"),
            ("0b101", "number"),
            ("077", "number"),
        ]
    );
    let runs = stacks(Java, &source);
    assert!(runs.contains(&(
        "\\n",
        vec![
            "source.java",
            "string.quoted.triple.java",
            "constant.character.escape.java"
        ]
    )));
    assert!(runs.contains(&(
        "x",
        vec![
            "source.java",
            "comment.block.javadoc.java",
            "variable.parameter.java"
        ]
    )));
    assert!(runs.contains(&(
        "0x1.fp-2F",
        vec!["source.java", "constant.numeric.hex.java"]
    )));
}

#[test]
fn apex_trigger_phrases_and_dml_have_distinct_boundaries() {
    let source = "trigger Audit on Account (before insert, after update) { update rows; }";
    assert_eq!(
        captures(Apex, source),
        [
            ("trigger", "keyword"),
            ("Audit", "type"),
            ("on", "keyword"),
            ("Account", "type"),
            ("(", "punctuation.bracket"),
            ("before insert", "keyword"),
            (",", "punctuation.delimiter"),
            ("after update", "keyword"),
            (")", "punctuation.bracket"),
            ("{", "punctuation.bracket"),
            ("update", "function.builtin"),
            ("rows", "variable"),
            (";", "punctuation.delimiter"),
            ("}", "punctuation.bracket"),
        ]
    );
    let selected: Vec<_> = stacks(Apex, source)
        .into_iter()
        .filter(|(text, _)| matches!(*text, "before" | "insert" | "update" | "rows"))
        .collect();
    assert_eq!(
        selected,
        [
            (
                "before",
                vec!["source.apex", "keyword.control.trigger.before.apex"]
            ),
            (
                "insert",
                vec!["source.apex", "keyword.operator.trigger.apex"]
            ),
            (
                "update",
                vec!["source.apex", "keyword.operator.trigger.apex"]
            ),
            ("update", vec!["source.apex", "support.function.apex"]),
            (
                "rows",
                vec!["source.apex", "entity.name.variable.local.apex"]
            ),
        ]
    );
}

#[test]
fn apex_scopes_only_indentation_before_line_comments() {
    let source = " \t// first\r\n  /* block */  // inline\r\n\t// last";
    let indent = "punctuation.whitespace.comment.leading.apex";
    let spaces: Vec<_> = stacks(Apex, source)
        .into_iter()
        .filter_map(|(text, scopes)| (scopes == ["source.apex", indent]).then_some(text))
        .collect();
    assert_eq!(spaces, [" \t", "\t"]);
    assert_eq!(
        captures(Apex, source),
        [
            ("// first", "comment"),
            ("/* block */", "comment"),
            ("// inline", "comment"),
            ("// last", "comment"),
        ]
    );
}

#[test]
fn apex_folds_keywords_and_limits_soql_to_the_query_body() {
    let source = "PuBlIc with sharing class Demo { @AuraEnabled public static List<Account> load(String name) { \
        List<Account> rows = [select Id from Account WHERE Name = :name ORDER BY Id DESC LIMIT 2]; \
        return rows[0]?.Name; } }";
    let selected: Vec<_> = captures(Apex, source)
        .into_iter()
        .filter(|(text, _)| {
            matches!(
                *text,
                "with sharing"
                    | "@"
                    | "AuraEnabled"
                    | "name"
                    | "select"
                    | "Id"
                    | "ORDER BY"
                    | "?."
                    | "Name"
            )
        })
        .collect();
    assert_eq!(
        selected,
        [
            ("with sharing", "keyword"),
            ("with sharing", "keyword"),
            ("@", "punctuation.special"),
            ("@", "punctuation.special"),
            ("AuraEnabled", "keyword"),
            ("name", "variable.parameter"),
            ("name", "variable.parameter"),
            ("select", "keyword"),
            ("Id", "property"),
            ("Name", "property"),
            ("name", "variable"),
            ("ORDER BY", "keyword"),
            ("Id", "property"),
            ("?.", "operator"),
            ("Name", "property"),
        ]
    );
    // The extension only recognizes uppercase SELECT. The language treats
    // these keywords case-insensitively, including mixed-case Apex modifiers.
    let selected: Vec<_> = stacks(Apex, source)
        .into_iter()
        .filter(|(text, _)| {
            matches!(
                *text,
                "PuBlIc"
                    | "with sharing"
                    | "@AuraEnabled"
                    | "name"
                    | "select"
                    | "from"
                    | "Name"
                    | "ORDER BY"
            )
        })
        .collect();
    assert_eq!(
        selected,
        [
            ("PuBlIc", vec!["source.apex", "storage.modifier.apex"]),
            ("with sharing", vec!["source.apex", "sharing.modifier.apex"]),
            (
                "@AuraEnabled",
                vec!["source.apex", "storage.type.annotation.apex"]
            ),
            (
                "name",
                vec!["source.apex", "entity.name.variable.parameter.apex"]
            ),
            (
                "select",
                vec!["source.apex", "keyword.operator.query.select.apex"]
            ),
            (
                "from",
                vec!["source.apex", "keyword.operator.query.from.apex"]
            ),
            ("Name", vec!["source.apex", "keyword.query.field.apex"]),
            (
                "name",
                vec!["source.apex", "entity.name.variable.local.apex"]
            ),
            (
                "ORDER BY",
                vec!["source.apex", "keyword.operator.query.orderby.apex"]
            ),
            (
                "Name",
                vec!["source.apex", "variable.other.object.property.apex"]
            ),
        ]
    );
}

#[test]
fn partial_headers_open_calls_and_malformed_strings_close_in_source_order() {
    fn check(lang: impl Language<Error = InvalidOutput> + Copy, source: &str) {
        for end in source.char_indices().map(|(i, _)| i).chain([source.len()]) {
            let prefix = &source[..end];
            captures(lang, prefix);
            let text: String = stacks(lang, prefix).into_iter().map(|(s, _)| s).collect();
            assert_eq!(text, prefix);
        }
        let deep = format!("{}x{}; return 1;", "f(".repeat(512), ")".repeat(512));
        assert!(captures(lang, &deep).contains(&("return", "keyword")));
        assert!(
            stacks(lang, &deep)
                .iter()
                .all(|(_, names)| names.len() < 140)
        );
    }
    check(
        Java,
        "@Anno(value=\"😀\\n\") record 案例(int x) { void run() { try { a.b(c(x)); } catch (Error e) {} } }",
    );
    check(
        Apex,
        "trigger Audit on Account (before insert) { List<Account> rows = [SELECT Id FROM Account WHERE Name = '例']; }",
    );
    let source = "\"unterminated\\\r\nint n = 2;";
    assert!(captures(Java, source).contains(&("2", "number")));
}

#[test]
fn compact_constructors_match_the_innermost_record() {
    let source = "record Track(int n) { record Cue(int t) { Cue {} } public Track { if (n < 0) throw new Error(); } static {} }";
    let tm = stacks(Java, source);
    for name in ["Track", "Cue"] {
        assert!(captures(Java, source).contains(&(name, "constructor")));
        assert!(tm.iter().any(|(word, scopes)| *word == name
            && scopes.ends_with(&[
                "meta.method.java",
                "meta.method.identifier.java",
                "entity.name.function.java"
            ])));
    }
    assert!(
        tm.iter()
            .any(|(word, scopes)| *word == "if" && scopes.contains(&"meta.method.body.java"))
    );
    assert!(!captures(Java, "record R(int i) { Other {} }").contains(&("Other", "constructor")));
    super::check_prefixes(Java, source);
}
