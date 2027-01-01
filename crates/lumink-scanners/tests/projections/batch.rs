use super::{captures, stacks};
use lumink_scanners::bat::Batch;

const ROOT: &str = "source.batchfile";
const COMMAND: &str = "keyword.command.batchfile";
const VARIABLE: &str = "variable.other.readwrite.batchfile";
const BEGIN: &str = "punctuation.definition.variable.begin.batchfile";
const END: &str = "punctuation.definition.variable.end.batchfile";
const SEP: &str = "punctuation.separator.batchfile";
const NUMBER: &str = "constant.numeric.batchfile";
const QUOTE: &str = "string.quoted.double.batchfile";
const SPECIAL: &str = "keyword.other.special-method.batchfile";

#[test]
fn prefixes_comments_and_labels_depend_on_command_position() {
    let src = "@EcHo off\r\n@ReM no !x!\r\n:: 静\r\n:done\r\necho REM :: :done & REM yes";
    assert_eq!(
        captures(Batch, src),
        [
            ("@EcHo off", "keyword"),
            ("@ReM no !x!", "comment"),
            (":: 静", "comment"),
            (":done", "label"),
            ("echo", "function"),
            ("REM", "string"),
            ("::", "string"),
            (":done", "string"),
            ("&", "operator"),
            ("REM yes", "comment"),
        ]
    );
    let rem = "comment.line.rem.batchfile";
    let colon = "comment.line.colon.batchfile";
    let at = "keyword.operator.at.batchfile";
    assert_eq!(
        stacks(Batch, "@EcHo off\r\n@ReM no !x!\r\n:: 静\r\n:done"),
        [
            ("@", vec![ROOT, at]),
            ("EcHo", vec![ROOT, COMMAND]),
            (" ", vec![ROOT]),
            ("off", vec![ROOT, SPECIAL]),
            ("@", vec![ROOT, at]),
            ("ReM", vec![ROOT, rem, "keyword.command.rem.batchfile"]),
            (" no !x!", vec![ROOT, rem]),
            (
                "::",
                vec![ROOT, colon, "punctuation.definition.comment.batchfile"]
            ),
            (" 静", vec![ROOT, colon]),
            (":", vec![ROOT, SEP]),
            ("done", vec![ROOT, SPECIAL]),
        ]
    );
}

#[test]
fn quoted_assignments_and_arguments_keep_their_distinct_boundaries() {
    let src = "set \"KEY=Hi %USER%!n!\"\necho \"%KEY%\" %ErrorLevel%";
    assert_eq!(
        captures(Batch, src),
        [
            ("set", "keyword"),
            ("KEY", "variable"),
            ("Hi ", "string"),
            ("%USER%", "variable"),
            ("!n!", "variable"),
            ("echo", "function"),
            ("\"%KEY%\"", "string"),
            ("%ErrorLevel%", "variable.special"),
            ("%ErrorLevel%", "variable"),
        ]
    );
    assert_eq!(
        stacks(Batch, "set \"KEY=Hi %USER%!n!\""),
        [
            ("set", vec![ROOT, COMMAND]),
            (" ", vec![ROOT]),
            (
                "\"",
                vec![ROOT, QUOTE, "punctuation.definition.string.begin.batchfile"]
            ),
            ("KEY", vec![ROOT, QUOTE, VARIABLE]),
            (
                "=",
                vec![ROOT, QUOTE, "keyword.operator.assignment.batchfile"]
            ),
            ("Hi ", vec![ROOT, QUOTE]),
            ("%", vec![ROOT, QUOTE, VARIABLE, BEGIN]),
            ("USER", vec![ROOT, QUOTE, VARIABLE]),
            ("%", vec![ROOT, QUOTE, VARIABLE, END]),
            ("!", vec![ROOT, QUOTE, VARIABLE, BEGIN]),
            ("n", vec![ROOT, QUOTE, VARIABLE]),
            ("!", vec![ROOT, QUOTE, VARIABLE, END]),
            (
                "\"",
                vec![ROOT, QUOTE, "punctuation.definition.string.end.batchfile"]
            ),
        ]
    );
}

#[test]
fn parameters_substrings_and_substitutions_have_independent_scopes() {
    assert_eq!(
        captures(Batch, "echo !X:~1,-2! %Y:a=b% %~dp0 %1 %*"),
        [
            ("echo", "function"),
            ("!X:~1,-2!", "variable"),
            ("%Y:a=b%", "variable"),
            ("%~dp0", "variable"),
            ("%1", "variable"),
            ("%*", "variable"),
        ]
    );
    let slice = "meta.variable.substring.batchfile";
    let replace = "meta.variable.substitution.batchfile";
    let text = "string.unquoted.batchfile";
    let param = "variable.parameter.batchfile";
    assert_eq!(
        stacks(Batch, "echo !X:~1,-2! %Y:a=b% %~dp0"),
        [
            ("echo", vec![ROOT, COMMAND]),
            (" ", vec![ROOT]),
            ("!", vec![ROOT, VARIABLE, BEGIN]),
            ("X", vec![ROOT, VARIABLE]),
            (":~", vec![ROOT, VARIABLE, slice, SEP]),
            ("1", vec![ROOT, VARIABLE, slice, NUMBER]),
            (",", vec![ROOT, VARIABLE, slice, SEP]),
            ("-2", vec![ROOT, VARIABLE, slice, NUMBER]),
            ("!", vec![ROOT, VARIABLE, END]),
            (" ", vec![ROOT]),
            ("%", vec![ROOT, VARIABLE, BEGIN]),
            ("Y", vec![ROOT, VARIABLE]),
            (":", vec![ROOT, VARIABLE, replace, SEP]),
            ("a", vec![ROOT, VARIABLE, replace, text]),
            ("=", vec![ROOT, VARIABLE, replace, SEP]),
            ("b", vec![ROOT, VARIABLE, replace, text]),
            ("%", vec![ROOT, VARIABLE, END]),
            (" ", vec![ROOT]),
            (
                "%",
                vec![ROOT, param, "punctuation.definition.variable.batchfile"]
            ),
            ("~dp0", vec![ROOT, param]),
        ]
    );
}

#[test]
fn for_headers_and_bodies_preserve_group_and_loop_scope() {
    let src = "for /l %%i in (1,1,10) do echo %%i";
    assert_eq!(
        captures(Batch, src),
        [
            (src, "keyword"),
            ("/l", "constant"),
            ("%%i", "variable"),
            ("(", "punctuation.bracket"),
            ("1,1,10", "string"),
            (")", "punctuation.bracket"),
            ("echo", "function"),
            ("%%i", "variable"),
        ]
    );
    let repeat = "meta.block.repeat.batchfile";
    let group = "meta.group.batchfile";
    let param = "variable.parameter.repeat.batchfile";
    let sigil = "punctuation.definition.variable.batchfile";
    assert_eq!(
        stacks(Batch, src),
        [
            (
                "for",
                vec![ROOT, repeat, "keyword.control.repeat.batchfile"]
            ),
            (" /l ", vec![ROOT, repeat]),
            ("%%", vec![ROOT, repeat, param, sigil]),
            ("i", vec![ROOT, repeat, param]),
            (" ", vec![ROOT, repeat]),
            (
                "in",
                vec![ROOT, repeat, "keyword.control.repeat.in.batchfile"]
            ),
            (" ", vec![ROOT, repeat]),
            (
                "(",
                vec![
                    ROOT,
                    repeat,
                    group,
                    "punctuation.section.group.begin.batchfile"
                ]
            ),
            ("1", vec![ROOT, repeat, group]),
            (",", vec![ROOT, repeat, group, SEP]),
            ("1", vec![ROOT, repeat, group]),
            (",", vec![ROOT, repeat, group, SEP]),
            ("10", vec![ROOT, repeat, group]),
            (
                ")",
                vec![
                    ROOT,
                    repeat,
                    group,
                    "punctuation.section.group.end.batchfile"
                ]
            ),
            (" ", vec![ROOT, repeat]),
            (
                "do",
                vec![ROOT, repeat, "keyword.control.repeat.do.batchfile"]
            ),
            (" ", vec![ROOT, repeat]),
            ("echo", vec![ROOT, repeat, COMMAND]),
            (" ", vec![ROOT, repeat]),
            ("%%", vec![ROOT, repeat, param, sigil]),
            ("i", vec![ROOT, repeat, param]),
        ]
    );

    let nested = "for %%f in (*.rs) do (\n for %%g in (*.cmd) do echo %%~ff %%~ng\n echo %%~ff\n)\necho 100%%";
    let vars: Vec<_> = captures(Batch, nested)
        .into_iter()
        .filter_map(|(s, k)| (k == "variable").then_some(s))
        .collect();
    assert_eq!(vars, ["%%f", "%%g", "%%~ff", "%%~ng", "%%~ff"]);
    assert!(
        stacks(Batch, nested).contains(&("%%", vec![ROOT, "constant.character.escape.batchfile"]))
    );
}

#[test]
fn for_set_literals_span_quotes_but_stop_at_expansions() {
    let src = r#"for %%A in ("%dir% !tag!.txt" "%~1") do echo "%dir%""#;
    assert_eq!(
        captures(Batch, src),
        [
            (src, "keyword"),
            ("%%A", "variable"),
            ("(", "punctuation.bracket"),
            ("\"", "string"),
            ("%dir%", "variable"),
            (" ", "string"),
            ("!tag!", "variable"),
            (".txt\" \"", "string"),
            ("%~1", "variable"),
            ("\"", "string"),
            (")", "punctuation.bracket"),
            ("echo", "function"),
            ("\"%dir%\"", "string"),
        ]
    );
    let repeat = "meta.block.repeat.batchfile";
    let group = "meta.group.batchfile";
    let runs = stacks(Batch, src);
    assert!(runs.contains(&("tag", vec![ROOT, repeat, group, QUOTE, VARIABLE])));
    assert!(runs.contains(&(".txt", vec![ROOT, repeat, group, QUOTE])));
    assert!(runs.contains(&("dir", vec![ROOT, repeat, QUOTE, VARIABLE])));
    super::check_prefixes(Batch, src);

    let nested = r#"for %%A in ("a)b;%part%" ^(x^) ) do echo %%A"#;
    assert!(captures(Batch, nested).contains(&("echo", "function")));
    assert!(stacks(Batch, nested).contains(&("a)b;", vec![ROOT, repeat, group, QUOTE])));
}

#[test]
fn conditionals_calls_and_jumps_enclose_their_arguments() {
    let src = "if /i not \"%a%\"==\"x\" (call :report %1) else (goto :EOF)";
    assert_eq!(
        captures(Batch, src),
        [
            (src, "keyword"),
            ("\"%a%\"", "string"),
            ("==", "operator"),
            ("\"x\"", "string"),
            ("(", "punctuation.bracket"),
            ("call :report %1", "keyword"),
            ("%1", "variable"),
            (")", "punctuation.bracket"),
            ("(", "punctuation.bracket"),
            ("goto :EOF", "keyword"),
            (")", "punctuation.bracket"),
        ]
    );
    assert_eq!(
        captures(Batch, "if errorlevel 1 exit /b 7"),
        [
            ("if errorlevel 1 exit /b 7", "keyword"),
            ("1", "number"),
            ("exit /b 7", "keyword"),
            ("7", "number"),
        ]
    );
    let group = "meta.group.batchfile";
    let runs = stacks(Batch, src);
    assert!(runs.contains(&("report", vec![ROOT, group, SPECIAL])));
    assert!(runs.contains(&("a", vec![ROOT, QUOTE, VARIABLE])));
    assert!(runs.contains(&(
        "goto",
        vec![ROOT, group, "keyword.control.statement.batchfile"]
    )));
    assert!(runs.contains(&("else", vec![ROOT, "keyword.control.conditional.batchfile"])));
}

#[test]
fn escapes_continuations_and_redirections_respect_command_boundaries() {
    let src = "echo h ^& ^\r\nrem >nul 2>&1 && dir /B | find \"x\"";
    assert_eq!(
        captures(Batch, src),
        [
            ("echo", "function"),
            ("h", "string"),
            ("^&", "string"),
            ("^", "string"),
            ("rem", "string"),
            (">", "operator"),
            ("nul", "string.special"),
            ("2>&1", "operator"),
            ("&&", "operator"),
            ("dir", "function"),
            ("/B", "constant"),
            ("|", "operator"),
            ("find", "function"),
            ("\"x\"", "string"),
        ]
    );
    let runs = stacks(Batch, src);
    assert!(runs.contains(&(">&", vec![ROOT, "keyword.operator.redirection.batchfile"])));
    assert!(runs.contains(&("nul", vec![ROOT, "constant.language.batchfile"])));
    assert!(runs.contains(&("2", vec![ROOT, NUMBER])));
    assert!(runs.contains(&("^", vec![ROOT, "constant.character.escape.batchfile"])));
    assert!(runs.contains(&("|", vec![ROOT, "keyword.operator.pipe.batchfile"])));
}

#[test]
fn set_modes_end_at_unescaped_command_separators() {
    let src = "set /a x+=1&set /p name=Name: ";
    assert_eq!(
        captures(Batch, src),
        [
            ("set", "keyword"),
            ("/a", "constant"),
            ("x+=1", "string"),
            ("&", "operator"),
            ("set", "keyword"),
            ("/p", "constant"),
            ("name", "variable"),
            ("Name: ", "string"),
        ]
    );
    let math = "meta.expression.set.batchfile";
    let prompt = "meta.prompt.set.batchfile";
    assert_eq!(
        stacks(Batch, src),
        [
            ("set", vec![ROOT, COMMAND]),
            (" /a ", vec![ROOT, math]),
            ("x", vec![ROOT, math, VARIABLE]),
            (
                "+=",
                vec![
                    ROOT,
                    math,
                    "keyword.operator.assignment.augmented.batchfile"
                ]
            ),
            ("1", vec![ROOT, math, NUMBER]),
            ("&", vec![ROOT, "keyword.operator.conditional.batchfile"]),
            ("set", vec![ROOT, COMMAND]),
            (" /p ", vec![ROOT]),
            ("name", vec![ROOT, prompt, VARIABLE]),
            (
                "=",
                vec![ROOT, prompt, "keyword.operator.assignment.batchfile"]
            ),
            ("Name: ", vec![ROOT, prompt]),
        ]
    );
}

#[test]
fn unfinished_input_and_excessive_nesting_do_not_poison_later_commands() {
    let src = "\u{feff}set \"名=未完%USER%\r\necho ^🍂 %BAD %OK%\rREM done";
    assert_eq!(
        captures(Batch, src),
        [
            ("set", "keyword"),
            ("名", "variable"),
            ("未完", "string"),
            ("%USER%", "variable"),
            ("echo", "function"),
            ("^🍂", "string"),
            ("%", "string"),
            ("BAD", "string"),
            ("%OK%", "variable"),
            ("REM done", "comment"),
        ]
    );
    let src = format!("{}\r\n@echo off", "if exist a (".repeat(500));
    assert_eq!(
        captures(Batch, &src).last(),
        Some(&("@echo off", "keyword"))
    );
    assert_eq!(
        stacks(Batch, &src).last(),
        Some(&("off", vec![ROOT, SPECIAL]))
    );
}

#[test]
fn file_loop_options_share_a_capture_but_keep_quoted_scopes() {
    let src = r#"FOR /F "tokens=1,* delims=:" %%A IN ('dir /b') DO @echo %%~nA"#;
    assert_eq!(
        captures(Batch, src),
        [
            (src, "keyword"),
            (r#"/F "tokens=1,* delims=:""#, "constant"),
            ("%%A", "variable"),
            ("(", "punctuation.bracket"),
            ("'dir /b'", "string"),
            (")", "punctuation.bracket"),
            ("echo", "function"),
            ("%%~nA", "variable"),
        ]
    );
    let repeat = "meta.block.repeat.batchfile";
    let runs = stacks(Batch, src);
    assert!(runs.contains(&("tokens=1,* delims=:", vec![ROOT, repeat, QUOTE])));
    assert!(runs.contains(&(
        "~nA",
        vec![ROOT, repeat, "variable.parameter.repeat.batchfile"]
    )));
}

#[test]
fn echo_keeps_escaped_text_and_switches_literal() {
    assert_eq!(
        captures(
            Batch,
            "echo(hi^&bye /b --help & if defined X echo ok & goto :EOF"
        ),
        [
            ("echo", "function"),
            ("(", "string"),
            ("hi^&bye", "string"),
            ("/b", "string"),
            ("--help", "string"),
            ("&", "operator"),
            ("if defined X echo ok", "keyword"),
            ("X", "string"),
            ("echo", "function"),
            ("ok", "string"),
            ("&", "operator"),
            ("goto :EOF", "keyword"),
        ]
    );
}
