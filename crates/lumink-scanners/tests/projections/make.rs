use super::{captures, stacks};
use lumink_scanners::makefile::Makefile;

const ROOT: &str = "source.makefile";
const RULE: &str = "meta.scope.target.makefile";
const TARGET: &str = "entity.name.function.target.makefile";
const DEPS: &str = "meta.scope.prerequisites.makefile";
const SEPARATOR: &str = "punctuation.separator.key-value.makefile";
const REF: &str = "string.interpolated.makefile";
const MARKER: &str = "punctuation.definition.variable.makefile";
const VAR: &str = "variable.other.makefile";
const RECIPE: &str = "meta.scope.recipe.makefile";
const SHELL: &str = "source.shell";
const STMT: &str = "meta.statement.shell";
const CMD: &str = "meta.statement.command.shell";
const ARG: &str = "meta.argument.shell";
const QUOTED: &str = "string.quoted.double.shell";

#[test]
fn substitution_reference_does_not_turn_prerequisites_into_an_assignment() {
    let text = "app: $(SRC:.c=.o) | obj";
    assert_eq!(
        captures(Makefile, text),
        [
            (":", "punctuation.delimiter"),
            ("$", "punctuation.special"),
            ("(", "punctuation.bracket"),
            ("SRC", "constant"),
            (":", "punctuation.delimiter"),
            ("=", "operator"),
            (")", "punctuation.bracket"),
            ("|", "punctuation.delimiter"),
        ]
    );
    assert_eq!(
        stacks(Makefile, text),
        [
            ("app", vec![ROOT, RULE, TARGET]),
            (":", vec![ROOT, RULE, SEPARATOR]),
            (" ", vec![ROOT, RULE, DEPS]),
            ("$(", vec![ROOT, RULE, DEPS, REF, MARKER]),
            ("SRC:.c=.o", vec![ROOT, RULE, DEPS, REF, VAR]),
            (")", vec![ROOT, RULE, DEPS, REF, MARKER]),
            (" | obj", vec![ROOT, RULE, DEPS]),
        ]
    );
}

#[test]
fn assignment_operators_win_over_rule_separators() {
    for op in ["=", ":=", "::=", ":::=", "?=", "+="] {
        let text = format!("override CC{op}clang");
        assert_eq!(
            captures(Makefile, &text),
            [
                ("override", "keyword"),
                ("CC", "string"),
                ("CC", "constant.builtin"),
                (op, "operator"),
                ("clang", "string"),
            ]
        );
    }
    let text = "debug: private override CFLAGS += -g";
    let runs = stacks(Makefile, text);
    assert!(runs.contains(&("CFLAGS", vec![ROOT, RULE, DEPS, VAR])));
    assert!(runs.contains(&("+=", vec![ROOT, RULE, DEPS, SEPARATOR])));
    assert!(captures(Makefile, text).contains(&("private", "keyword")));
}

#[test]
fn patterns_grouped_targets_and_escaped_colons() {
    let text = ".PHONY: clean\nclean::\nfoo\\:bar %.o &: %.c | cache # build";
    assert_eq!(
        captures(Makefile, text),
        [
            (".PHONY", "constant.macro"),
            (":", "punctuation.delimiter"),
            ("clean", "constant.macro"),
            ("::", "punctuation.delimiter"),
            ("%.o", "string.regex"),
            ("&:", "punctuation.delimiter"),
            ("%.c", "string.regex"),
            ("|", "punctuation.delimiter"),
            ("# build", "comment"),
        ]
    );
    let runs = stacks(Makefile, text);
    assert!(runs.contains(&(
        ".PHONY",
        vec![ROOT, RULE, "support.function.target.PHONY.makefile"]
    )));
    assert!(runs.contains(&("foo\\:bar", vec![ROOT, RULE, TARGET])));
    assert!(runs.contains(&(
        "#",
        vec![
            ROOT,
            RULE,
            DEPS,
            "comment.line.number-sign.makefile",
            "punctuation.definition.comment.makefile"
        ]
    )));
}

#[test]
fn nested_calls_keep_argument_boundaries_and_variable_scopes() {
    let text = "$(if $(dir),$(info yes),${dir src/})";
    let names = captures(Makefile, text);
    assert!(names.contains(&("dir", "constant")));
    assert!(names.contains(&("dir", "keyword.function")));
    assert!(names.contains(&("yes", "text.note")));
    assert_eq!(names.iter().filter(|(s, _)| *s == ",").count(), 2);

    let grouped = captures(Makefile, "$(call f,(x,y),z)");
    assert!(grouped.contains(&("(x,y)", "string")));
    assert_eq!(grouped.iter().filter(|(s, _)| *s == ",").count(), 2);

    let call = "meta.scope.function-call.makefile";
    let runs = stacks(Makefile, text);
    assert!(runs.contains(&("dir", vec![ROOT, REF, call, REF, VAR])));
    assert!(runs.contains(&(
        "dir",
        vec![ROOT, REF, call, REF, call, "support.function.dir.makefile"]
    )));
    assert!(runs.contains(&(
        ",",
        vec![
            ROOT,
            REF,
            call,
            "punctuation.separator.delimeter.comma.makefile"
        ]
    )));
}

#[test]
fn directives_nest_and_endef_closes_only_the_definition() {
    let text = "ifeq ($(x),a:b)\noverride define label\n# $(1)\nendef\nelse ifdef Y\n-include lib.mk\nendif\nx = ok";
    let condition = "meta.scope.conditional.makefile";
    let names = captures(Makefile, text);
    assert!(names.contains(&("# $(1)\n", "string")));
    assert!(names.contains(&("else", "conditional")));
    assert!(names.contains(&("ifdef", "conditional")));
    assert!(names.contains(&("-include", "include")));
    assert!(!names.iter().any(|(_, role)| *role == "comment"));
    let runs = stacks(Makefile, text);
    assert!(runs.contains(&(
        "x",
        vec![ROOT, condition, "meta.scope.condition.makefile", REF, VAR]
    )));
    assert!(runs.contains(&(
        "endef",
        vec![ROOT, condition, condition, "keyword.control.endef.makefile"]
    )));
    assert!(runs.contains(&(
        "else ifdef",
        vec![ROOT, condition, "keyword.control.else.makefile"]
    )));
    assert!(runs.contains(&("x", vec![ROOT, VAR])));
}

#[test]
fn comment_continuations_and_escaped_hashes() {
    let text = "V = λ\\#tag # note\\\r\nall: $(X)\r\nok: dep";
    assert_eq!(
        captures(Makefile, text),
        [
            ("V", "string"),
            ("V", "constant"),
            ("=", "operator"),
            ("λ\\#tag ", "string"),
            ("# note\\\r\nall: $(X)", "comment"),
            (":", "punctuation.delimiter"),
        ]
    );
    let runs = stacks(Makefile, text);
    assert!(runs.contains(&(
        "\\",
        vec![
            ROOT,
            "comment.line.number-sign.makefile",
            "constant.character.escape.continuation.makefile"
        ]
    )));
    assert!(runs.contains(&("ok", vec![ROOT, RULE, TARGET])));
}

#[test]
fn quoted_arguments_keep_make_references_and_shell_variables_distinct() {
    let text = "\t@echo \"$(V): $$HOME\" # end";
    assert_eq!(
        captures(Makefile, text),
        [
            ("@", "operator"),
            ("echo", "string"),
            ("echo", "function"),
            ("\"$(V): $$HOME\"", "string"),
            ("$", "punctuation.special"),
            ("(", "punctuation.bracket"),
            ("V", "constant"),
            (")", "punctuation.bracket"),
            ("$$", "operator"),
            ("$$", "punctuation.special"),
            ("HOME", "variable"),
            ("# end", "comment"),
        ]
    );
    let runs = stacks(Makefile, text);
    assert!(runs.contains(&("@", vec![ROOT, RECIPE, "keyword.control.@.makefile"])));
    assert!(runs.contains(&(
        "V",
        vec![ROOT, RECIPE, SHELL, STMT, CMD, ARG, QUOTED, REF, VAR]
    )));
    assert!(runs.contains(&(
        "HOME",
        vec![
            ROOT,
            RECIPE,
            SHELL,
            STMT,
            CMD,
            ARG,
            QUOTED,
            "variable.other.normal.shell"
        ]
    )));
}

#[test]
fn adjacent_edits_keep_their_parent_quote_across_a_stripped_prefix() {
    let text = ".ONESHELL:\nt:\n\t@echo \"α$(A)$(B)$$v\\\r\n\t$@!\"\n";
    super::check_prefixes(Makefile, text);
    let names = captures(Makefile, text);
    assert!(names.contains(&("\"α$(A)$(B)$$v\\\r\n\t$@!\"", "string")));
    assert!(names.contains(&("v", "variable")));
    let runs = stacks(Makefile, text);
    for name in ["A", "B"] {
        assert!(runs.contains(&(
            name,
            vec![ROOT, RECIPE, SHELL, STMT, CMD, ARG, QUOTED, REF, VAR]
        )));
    }
    assert!(runs.contains(&(
        "$@",
        vec![
            ROOT,
            RECIPE,
            SHELL,
            STMT,
            CMD,
            ARG,
            QUOTED,
            "variable.language.makefile"
        ]
    )));
    assert!(runs.contains(&("!", vec![ROOT, RECIPE, SHELL, STMT, CMD, ARG, QUOTED])));
}

#[test]
fn make_keeps_its_automatic_variables_even_in_single_quotes() {
    let text = "t: ; @echo '$<' $(@D) $^";
    let names = captures(Makefile, text);
    for part in ["<", "@", "D", "^"] {
        assert!(names.contains(&(part, "punctuation.special")));
    }
    let runs = stacks(Makefile, text);
    assert!(runs.contains(&(
        "$<",
        vec![
            ROOT,
            RECIPE,
            SHELL,
            STMT,
            CMD,
            ARG,
            "string.quoted.single.shell",
            "variable.language.makefile"
        ]
    )));
    assert!(runs.contains(&("@D", vec![ROOT, RECIPE, SHELL, STMT, CMD, ARG, REF, VAR])));
}

#[test]
fn shell_assignments_command_substitutions_and_nested_functions() {
    let text = "NAME != echo $$USER\nrun: ; echo $$(uname) $(shell date) $(CC)";
    let names = captures(Makefile, text);
    assert!(names.contains(&("!=", "operator")));
    assert!(names.contains(&("USER", "variable")));
    assert!(names.contains(&("$$(uname)", "embedded")));
    assert!(names.contains(&("date", "function")));
    assert!(names.contains(&("shell", "keyword.function")));
    assert!(names.contains(&("CC", "constant.builtin")));
    assert!(!names.contains(&("CC", "function")));
}

#[test]
fn custom_prefix_and_one_shell_preserve_control_blocks() {
    let text = "SHELL = /bin/bash\n.RECIPEPREFIX = >\n.ONESHELL:\na: ; if [[ $$X ]]; then\n>echo $(CC)\n>fi";
    let names = captures(Makefile, text);
    assert!(names.contains(&("[[", "punctuation.bracket")));
    assert!(names.contains(&("X", "variable")));
    assert!(!names.contains(&(">", "operator")));
    let runs = stacks(Makefile, text);
    assert!(runs.contains(&(
        "fi",
        vec![
            ROOT,
            RECIPE,
            SHELL,
            "meta.scope.if-block.shell",
            "keyword.control.fi.shell"
        ]
    )));
    assert!(!captures(Makefile, "a:\n\t[[ $$X ]]").contains(&("[[", "punctuation.bracket")));
}

#[test]
fn partial_and_deep_references_stop_at_the_logical_line() {
    let source = "all: $(wildcard src/*.c) \\\r\n 路径.mk\r\n\t@echo \"$(目录) \\\r\n\t$$HOME\"";
    super::check_prefixes(Makefile, source);
    let runs = stacks(Makefile, source);
    assert!(runs.contains(&(
        "目录",
        vec![ROOT, RECIPE, SHELL, STMT, CMD, ARG, QUOTED, REF, VAR]
    )));
    assert!(runs.contains(&(
        "\\",
        vec![
            ROOT,
            RULE,
            DEPS,
            "constant.character.escape.continuation.makefile"
        ]
    )));
    let text = format!("V := {}x\nall: ok", "$(if x,".repeat(4096));
    assert!(captures(Makefile, &text).contains(&("all", "constant.macro")));
    assert!(stacks(Makefile, &text).contains(&("all", vec![ROOT, RULE, TARGET])));
}
