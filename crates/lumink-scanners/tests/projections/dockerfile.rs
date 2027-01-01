use super::{captures, stacks};
use lumink_scanners::dockerfile::Dockerfile;

const ROOT: &str = "source.dockerfile";
const INSTRUCTION: &str = "keyword.other.special-method.dockerfile";
const STRING: &str = "string.quoted.double.dockerfile";

#[test]
fn comments_flags_and_stage_aliases_have_distinct_positions() {
    let src = "  # note\r\nfRoM --platform=$BUILDPLATFORM alpine:3 AS build\nONBUILD COPY --from=build /a /b";
    assert_eq!(
        captures(Dockerfile, src),
        [
            ("# note", "comment"),
            ("fRoM", "keyword"),
            ("$BUILDPLATFORM", "none"),
            ("$", "punctuation.special"),
            ("BUILDPLATFORM", "constant"),
            (":", "operator"),
            ("AS", "keyword"),
            ("ONBUILD", "keyword"),
            ("COPY", "keyword")
        ]
    );
    assert_eq!(
        stacks(Dockerfile, src),
        [
            (
                "  ",
                vec![ROOT, "punctuation.whitespace.comment.leading.dockerfile"]
            ),
            (
                "#",
                vec![
                    ROOT,
                    "comment.line.number-sign.dockerfile",
                    "punctuation.definition.comment.dockerfile"
                ]
            ),
            (" note", vec![ROOT, "comment.line.number-sign.dockerfile"]),
            ("fRoM", vec![ROOT, INSTRUCTION]),
            (" --platform=$BUILDPLATFORM alpine:3 ", vec![ROOT]),
            ("AS", vec![ROOT, INSTRUCTION]),
            (" build", vec![ROOT]),
            ("ONBUILD", vec![ROOT, "keyword.control.dockerfile"]),
            (" ", vec![ROOT]),
            ("COPY", vec![ROOT, INSTRUCTION]),
            (" --from=build /a /b", vec![ROOT])
        ]
    );
}

#[test]
fn registry_ports_and_digest_colons_do_not_form_tags() {
    let src = "FROM registry:5000/ns/img:v1@sha256:abc as builder\nUSER app:staff\nRUNNER AS";
    assert_eq!(
        captures(Dockerfile, src),
        [
            ("FROM", "keyword"),
            (":", "operator"),
            (":", "punctuation.special"),
            ("@", "operator"),
            ("@", "punctuation.special"),
            ("as", "keyword"),
            ("USER", "keyword"),
            (":", "operator")
        ]
    );
}

#[test]
fn expansion_masks_quoted_defaults_and_preserves_nested_dollar_boundaries() {
    let src = r#"ENV name="${name:-${USER}}" literal='$HOME' path=\$FOO"#;
    assert_eq!(
        captures(Dockerfile, src),
        [
            ("ENV", "keyword"),
            (r#""${name:-${USER}}""#, "string"),
            ("${name:-${USER}}", "none"),
            ("$", "punctuation.special"),
            ("{", "punctuation.special"),
            ("${USER}", "none"),
            ("$", "punctuation.special"),
            ("{", "punctuation.special"),
            ("USER", "constant"),
            ("}", "punctuation.special"),
            ("}", "punctuation.special"),
            ("'$HOME'", "string")
        ]
    );
}

#[test]
fn json_commands_never_expand_their_arguments() {
    let src = r#"CMD ["echo", "x\t$HOME"]"#;
    assert_eq!(
        captures(Dockerfile, src),
        [
            ("CMD", "keyword"),
            (r#""echo""#, "string"),
            (r#""x\t$HOME""#, "string")
        ]
    );
    assert_eq!(
        stacks(Dockerfile, src),
        [
            ("CMD", vec![ROOT, INSTRUCTION]),
            (" [", vec![ROOT]),
            (r#""echo""#, vec![ROOT, STRING]),
            (", ", vec![ROOT]),
            ("\"x", vec![ROOT, STRING]),
            (
                "\\t",
                vec![ROOT, STRING, "constant.character.escaped.dockerfile"]
            ),
            ("$HOME\"", vec![ROOT, STRING]),
            ("]", vec![ROOT])
        ]
    );
    for op in [
        "RUN",
        "ENTRYPOINT",
        "HEALTHCHECK --interval=2s CMD",
        "ONBUILD RUN",
    ] {
        let src = format!("{op} [\\\n  \"echo\", \"$HOME\", \"<<TXT\"]\nWORKDIR /app");
        let spans = captures(Dockerfile, &src);
        assert!(spans.contains(&(r#""$HOME""#, "string")));
        assert_eq!(spans.last(), Some(&("WORKDIR", "keyword")));
        assert!(
            stacks(Dockerfile, &src)
                .iter()
                .all(|(_, path)| !path.contains(&"source.shell"))
        );
    }
}

#[test]
fn shell_test_syntax_and_nested_instructions_retain_the_shell_scopes() {
    let src = "HEALTHCHECK --retries=2 CMD [ \"$USER\" = root ] && echo ok";
    let spans = captures(Dockerfile, src);
    assert_eq!(
        &spans[..3],
        &[
            ("HEALTHCHECK", "keyword"),
            ("CMD", "keyword"),
            ("[", "punctuation.bracket")
        ]
    );
    assert!(spans.contains(&("USER", "variable")));
    let src = "ONBUILD RUN --mount=type=cache,target=/cache echo \"$HOME\"";
    assert!(stacks(Dockerfile, src).contains(&(
        "HOME",
        vec![
            ROOT,
            "source.shell",
            "meta.statement.shell",
            "meta.statement.command.shell",
            "meta.argument.shell",
            "string.quoted.double.shell",
            "variable.other.normal.shell"
        ]
    )));
}

#[test]
fn shell_selection_belongs_to_a_stage_and_its_children() {
    let src = r#"FROM base AS build
SHELL ["/bin/bash", "-c"]
ONBUILD SHELL ["/bin/sh", "-c"]
RUN [[ $a == 1 ]]
FROM BUILD
RUN [[ $b == 2 ]]
FROM scratch
RUN [[ $c == 3 ]]
SHELL ["cmd", "/C"]
RUN [[ $d == 4 ]]"#;
    let tests: Vec<_> = captures(Dockerfile, src)
        .into_iter()
        .filter(|(text, _)| *text == "[[")
        .collect();
    assert_eq!(
        tests,
        [
            ("[[", "punctuation.bracket"),
            ("[[", "punctuation.bracket"),
            ("[[", "string"),
            ("[[", "function")
        ]
    );
}

#[test]
fn docker_joins_are_removed_before_scanning_shell_quotes() {
    let src = "\u{feff}# syntax=docker/dockerfile:1\r\n# escape=`\r\nRUN echo \"α`   \r\n  # skip `\r\n\r\nβ $HOME\"\r\nCOPY a b";
    let spans = captures(Dockerfile, src);
    assert!(spans.contains(&("\"α`   \r\n  # skip `\r\n\r\nβ $HOME\"", "string")));
    assert!(spans.contains(&("# skip `", "comment")));
    assert!(spans.contains(&("HOME", "variable")));
    assert_eq!(spans.last(), Some(&("COPY", "keyword")));
    assert!(
        stacks(Dockerfile, src)
            .iter()
            .any(|(s, p)| *s == "β " && p.last() == Some(&"string.quoted.double.shell"))
    );
    let src = "# ordinary\n# escape=`\n# comment \\\nRUN echo done \\\\ \nFROM next";
    assert!(captures(Dockerfile, src).contains(&("RUN", "keyword")));
    assert!(captures(Dockerfile, src).contains(&("FROM", "keyword")));
}

#[test]
fn multiple_copy_documents_terminate_in_order_on_exact_lines_only() {
    let src = "COPY <<'A' <<-B /dest/\r\nA more\r\nRUN $X\r\nA\r\n\t$Y\r\n\tB\r\nENV X=1";
    assert_eq!(
        captures(Dockerfile, src),
        [
            ("COPY", "keyword"),
            ("<<'A'", "keyword"),
            ("<<-B", "keyword"),
            ("A more", "string"),
            ("RUN $X", "string"),
            ("A", "keyword"),
            ("\t$Y", "string"),
            ("$Y", "none"),
            ("$", "punctuation.special"),
            ("Y", "constant"),
            ("B", "keyword"),
            ("ENV", "keyword")
        ]
    );
    let runs = stacks(Dockerfile, src);
    assert!(runs.contains(&("RUN $X", vec![ROOT, "string.quoted.heredoc.no-indent"])));
    assert!(runs.contains(&("\t$Y", vec![ROOT, "string.unquoted.heredoc.indent"])));
}

#[test]
fn a_run_script_uses_its_interpreter_but_redirected_data_stays_data() {
    let src = "RUN <<'SH'\n#!/usr/bin/env bash\n[[ $NAME == ok ]]\nSH\nRUN cat <<'DATA'\nFROM $NAME\nDATA\n";
    let spans = captures(Dockerfile, src);
    assert!(spans.contains(&("[[", "punctuation.bracket")));
    assert!(spans.contains(&("NAME", "variable")));
    assert!(spans.contains(&("FROM $NAME", "string")));
    assert!(!spans.contains(&("FROM", "keyword")));
    assert!(
        stacks(Dockerfile, src)
            .iter()
            .any(|(s, p)| *s == "NAME" && p.contains(&"source.shell"))
    );
    let src = "RUN <<EOF\n#!/usr/bin/python3\nprint('$NAME')\nEOF\nRUN echo '<<OTHER'\nCMD app";
    let spans = captures(Dockerfile, src);
    assert!(!spans.contains(&("NAME", "variable")));
    assert!(spans.contains(&("CMD", "keyword")));
}

#[test]
fn unfinished_input_keeps_each_projection_bounded() {
    let src = "# escape=\\\nRUN --mount=type=tmpfs \\\n\t# 你好\n  <<-'脚本'\n\techo \"$x\"\n\t脚本\nENV p=\"${A:-${B}}\"\nCMD [\"echo\", \"$HOME\"]";
    super::check_prefixes(Dockerfile, src);
}

#[test]
fn a_join_inside_an_empty_shell_expression_preserves_the_child_boundaries() {
    // The empty parameter body opens to the right of the stripped bytes
    // and closes at the same shell position to their left.
    for src in [
        "RUN ${\\\n}",
        "RUN ${\\\r\n # hidden\r\n}",
        "RUN \\\n${\\\n}",
    ] {
        let spans = captures(Dockerfile, src);
        assert!(spans.contains(&("}", "punctuation.bracket")));
        assert!(
            stacks(Dockerfile, src)
                .iter()
                .any(|(s, p)| *s == "}" && p.contains(&"source.shell"))
        );
    }
}

#[test]
fn array_paths_and_array_commands_have_different_expansion_rules() {
    let src = r#"COPY --from=build ["$OUT/a", "/opt/"]
ADD ["$SRC/a", "/etc/"]
VOLUME ["$DATA"]
RUN ["echo", "$LITERAL"]"#;
    let vars: Vec<_> = captures(Dockerfile, src)
        .into_iter()
        .filter_map(|(text, kind)| (kind == "constant").then_some(text))
        .collect();
    assert_eq!(vars, ["OUT", "SRC", "DATA"]);
}

#[test]
fn heredoc_interpreters_and_stage_shells_are_independent() {
    let src = "SHELL [\"/usr/bin/env\", \"bash\", \"-c\"]\nRUN [[ $A ]]\nRUN <<-EOF\n\t#!/bin/sh\n\t[[ $B ]]\n\tEOF\nRUN echo $((1 <<2))\nRUN [[ $C ]]";
    let spans = captures(Dockerfile, src);
    let tests: Vec<_> = spans
        .iter()
        .filter_map(|&(text, role)| (text == "[[").then_some(role))
        .collect();
    assert_eq!(
        tests,
        [
            "punctuation.bracket",
            "string",
            "function",
            "punctuation.bracket"
        ]
    );
    assert!(spans.contains(&("#!/bin/sh", "keyword.directive")));
    assert!(
        stacks(Dockerfile, src)
            .iter()
            .any(|(s, p)| *s == "C" && p.contains(&"source.shell"))
    );
}

#[test]
fn stage_kornshell_and_docker_values_use_separate_grammars() {
    let src = "SHELL [\"/usr/bin/ksh93\", \"-c\"]\nRUN integer N=1\nENV A=\"hello\\\n  # $IGNORE\n $NAME\"";
    let caps = captures(Dockerfile, src);
    assert!(caps.contains(&("integer", "keyword")));
    assert!(caps.contains(&("# $IGNORE", "comment")));
    assert!(!caps.contains(&("IGNORE", "constant")));
    assert!(caps.contains(&("NAME", "constant")));
    assert!(stacks(Dockerfile, src).contains(&(
        "#",
        vec![
            ROOT,
            STRING,
            "comment.line.number-sign.dockerfile",
            "punctuation.definition.comment.dockerfile"
        ]
    )));
}
