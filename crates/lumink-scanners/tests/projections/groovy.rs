use super::{captures, stacks};
use lumink_scanners::groovy::Groovy;

#[test]
fn method_and_interpolated_call_retain_parent_first_query_order() {
    let src = r#"def hi(String who) { return "Hi ${who.toUpperCase()}" }"#;
    let bracket = "punctuation.bracket";
    assert_eq!(
        captures(Groovy, src),
        [
            ("def", "keyword"),
            ("hi", "variable"),
            ("hi", "function"),
            ("(", bracket),
            ("String", "variable"),
            ("String", "type"),
            ("who", "variable"),
            ("who", "variable"),
            (")", bracket),
            ("{", bracket),
            ("return", "keyword"),
            (r#""Hi ${who.toUpperCase()}""#, "string"),
            ("$", "string.special.symbol"),
            ("{", bracket),
            ("who", "variable"),
            (".", "punctuation.delimiter"),
            ("toUpperCase", "variable"),
            ("toUpperCase", "function"),
            ("(", bracket),
            (")", bracket),
            ("}", bracket),
            ("}", bracket),
        ]
    );
    let actual = stacks(Groovy, src);
    let scope = |text| {
        actual
            .iter()
            .find(|(value, _)| *value == text)
            .unwrap()
            .1
            .as_slice()
    };
    let root = "source.groovy";
    let method = "meta.definition.method.groovy";
    let signature = "meta.definition.method.signature.java";
    assert_eq!(
        scope("hi"),
        [root, method, signature, "entity.name.function.java"]
    );
    assert_eq!(
        scope("who"),
        [
            root,
            method,
            signature,
            "meta.method.parameters.groovy",
            "meta.method.parameter.groovy",
            "variable.parameter.method.groovy",
        ]
    );
    assert_eq!(
        scope("who.toUpperCase()"),
        [
            root,
            method,
            "meta.method.body.java",
            "string.quoted.double.groovy",
            "source.groovy.embedded.source"
        ]
    );
}

#[test]
fn call_and_embedded_expression_preserve_textmate_boundaries() {
    let root = "source.groovy";
    let call = "meta.method-call.groovy";
    let number = "constant.numeric.groovy";
    assert_eq!(
        stacks(Groovy, "foo(1, 2)"),
        [
            ("foo", vec![root, call, "meta.method.groovy"]),
            (
                "(",
                vec![
                    root,
                    call,
                    "punctuation.definition.method-parameters.begin.groovy"
                ]
            ),
            ("1", vec![root, call, number]),
            (
                ",",
                vec![
                    root,
                    call,
                    "punctuation.definition.seperator.parameter.groovy"
                ]
            ),
            (" ", vec![root, call]),
            ("2", vec![root, call, number]),
            (
                ")",
                vec![
                    root,
                    call,
                    "punctuation.definition.method-parameters.end.groovy"
                ]
            ),
        ]
    );
    let var = "meta.definition.variable.groovy";
    let string = "string.quoted.double.groovy";
    let embedded = "source.groovy.embedded.source";
    let delim = "punctuation.section.embedded.groovy";
    assert_eq!(
        stacks(Groovy, r#"def s = "Hi ${who}""#),
        [
            ("def", vec![root, var, "storage.type.def.groovy"]),
            (" ", vec![root, var]),
            ("s", vec![root, var, "meta.definition.variable.name.groovy"]),
            (" ", vec![root, var]),
            ("=", vec![root, var, "keyword.operator.assignment.groovy"]),
            (" ", vec![root, var]),
            (
                "\"",
                vec![
                    root,
                    var,
                    string,
                    "punctuation.definition.string.begin.groovy"
                ]
            ),
            ("Hi ", vec![root, var, string]),
            ("${", vec![root, var, string, embedded, delim]),
            ("who", vec![root, var, string, embedded]),
            ("}", vec![root, var, string, embedded, delim]),
            (
                "\"",
                vec![
                    root,
                    var,
                    string,
                    "punctuation.definition.string.end.groovy"
                ]
            ),
        ]
    );
}

#[test]
fn gradle_and_jenkins_commands_do_not_need_parentheses() {
    let src = "plugins { id 'java' }\r\ndependencies { implementation 'org:lib:1.0' }\r\n\
        pipeline { stages { stage('Build') { steps { echo \"😀\" } } } }";
    let names: Vec<_> = captures(Groovy, src)
        .into_iter()
        .filter_map(|(text, role)| (role == "function").then_some(text))
        .collect();
    assert_eq!(
        names,
        [
            "plugins",
            "id",
            "dependencies",
            "implementation",
            "stages",
            "stage",
            "steps",
            "echo"
        ]
    );
    assert!(stacks(Groovy, src).contains(&(
        "stage",
        vec![
            "source.groovy",
            "meta.method-call.groovy",
            "meta.method.groovy"
        ]
    )));
}

#[test]
fn slashy_literals_and_division_use_expression_context() {
    let src = r#"def ratio = a / 2 / 3
def r = ~/ab\d+\/c/
def raw = $/hello $name $$ $/ end/$
def x = "$foo.bar${x}""#;
    let actual = captures(Groovy, src);
    assert!(actual.contains(&(r#"/ab\d+\/c/"#, "string")));
    assert!(actual.contains(&("$/hello $name $$ $/ end/$", "string")));
    assert!(actual.contains(&("foo.bar", "variable")));
    let escapes: Vec<_> = actual
        .iter()
        .filter_map(|(text, role)| (*role == "string.escape").then_some(*text))
        .collect();
    assert_eq!(escapes, [r"\/", "$$", "$/"]);
    let runs = stacks(Groovy, src);
    let divisions = runs
        .iter()
        .filter(|(text, scopes)| {
            *text == "/" && scopes.ends_with(&["keyword.operator.arithmetic.groovy"])
        })
        .count();
    assert_eq!(divisions, 2);
    assert!(runs.iter().any(|(text, scopes)| *text == "/$"
        && scopes.ends_with(&[
            "string.regexp.groovy",
            "punctuation.definition.string.regexp.end.groovy"
        ])));
}

#[test]
fn maps_closure_parameters_and_members_are_independent() {
    let src = "def m = [key: 1, flag: null]\nm.each { k, v -> println v?.size() ?: 0 }";
    assert_eq!(
        captures(Groovy, src)
            .iter()
            .filter(|&&entry| entry == ("key", "variable"))
            .count(),
        2
    );
    let runs = stacks(Groovy, src);
    assert!(runs.contains(&(
        "key",
        vec![
            "source.groovy",
            "meta.definition.variable.groovy",
            "meta.structure.groovy",
            "constant.other.key.groovy"
        ]
    )));
    assert!(runs.contains(&(
        "v",
        vec![
            "source.groovy",
            "meta.closure.parameters.groovy",
            "meta.closure.parameter.groovy",
            "variable.parameter.method.groovy"
        ]
    )));
    assert!(runs.contains(&(
        "?.",
        vec!["source.groovy", "keyword.operator.safe-navigation.groovy"]
    )));
    assert!(runs.contains(&("?:", vec!["source.groovy", "keyword.operator.elvis.groovy"])));
}

#[test]
fn truncated_literals_recover_without_splitting_utf8_or_leaking_scopes() {
    let src = r#"@Action(value = "é")
class Build extends Job {
  def go(List<String> args, int n = 2) {
    def plain = '''a
${args}'''
    echo """😀 ${args.collect { x -> "$x" }}"""
    def raw = $/${foo("名")} $$ $/ /$
  }
}"#;
    for (end, _) in src.char_indices().chain([(src.len(), '\0')]) {
        let prefix = &src[..end];
        captures(Groovy, prefix);
        let text: String = stacks(Groovy, prefix)
            .into_iter()
            .map(|(text, _)| text)
            .collect();
        assert_eq!(text, prefix.replace('\n', ""));
    }
    let src = "def bad = \"oops\r\ndef ok = true";
    assert!(captures(Groovy, src).contains(&("true", "boolean")));
    assert!(stacks(Groovy, src).contains(&(
        "true",
        vec![
            "source.groovy",
            "meta.definition.variable.groovy",
            "constant.language.groovy"
        ]
    )));
}

#[test]
fn switch_labels_and_spread_members_keep_their_own_operator_boundaries() {
    let source = "switch (x) { case Task: jobs*.run(); break; default: return null }";
    let zed = captures(Groovy, source);
    assert!(zed.contains(&("default", "keyword")));
    assert!(zed.contains(&("*.", "operator")));
    assert_eq!(zed.iter().filter(|&&(text, _)| text == "Task").count(), 1);

    let runs = stacks(Groovy, source);
    let root = "source.groovy";
    assert!(runs.contains(&(
        "Task",
        vec![root, "meta.case.groovy", "storage.type.groovy"]
    )));
    assert!(runs.contains(&(
        ":",
        vec![
            root,
            "meta.case.groovy",
            "punctuation.definition.case-terminator.groovy"
        ]
    )));
    assert!(runs.contains(&("*", vec![root, "keyword.operator.arithmetic.groovy"])));
    assert!(runs.contains(&(".", vec![root, "keyword.operator.navigation.groovy"])));
}

#[test]
fn imports_annotations_and_class_members_close_at_different_boundaries() {
    let src = "#!/usr/bin/env groovy\r\nimport static org.Tools.get\r\n\
        @Build(name = 'ci')\r\nclass Job extends Task {\r\n\
        private static final List<String> NAMES = ['x']\r\n}\r\n// end";
    let zed = captures(Groovy, src);
    assert!(zed.contains(&("@Build(name = 'ci')", "attribute")));
    assert!(zed.contains(&("Job", "type")));
    assert!(zed.contains(&("String", "type")));
    assert!(zed.contains(&("NAMES", "constant")));
    let runs = stacks(Groovy, src);
    let root = "source.groovy";
    let class = "meta.definition.class.groovy";
    assert!(runs.contains(&(
        "import static",
        vec![
            root,
            "meta.import.groovy",
            "keyword.other.import.static.groovy"
        ]
    )));
    assert!(runs.contains(&(
        "@Build",
        vec![
            root,
            "meta.declaration.annotation.groovy",
            "storage.type.annotation.groovy"
        ]
    )));
    assert!(runs.contains(&(
        "NAMES",
        vec![
            root,
            class,
            "meta.class.body.groovy",
            "meta.definition.variable.groovy",
            "constant.variable.groovy"
        ]
    )));
    assert!(runs.contains(&(
        "}",
        vec![root, class, "punctuation.section.class.end.groovy"]
    )));
    assert!(runs.contains(&(" end", vec![root, "comment.line.double-slash.groovy"])));
}
