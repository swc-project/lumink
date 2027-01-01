use super::{captures, stacks};
use lumink_scanners::powershell::PowerShell;

const ROOT: &str = "source.powershell";
const CMDLET: &str = "support.function.powershell";
const VARIABLE: &str = "variable.other.readwrite.powershell";
const MEMBER: &str = "variable.other.member.powershell";
const SCOPE: &str = "storage.modifier.scope.powershell";
const SIGIL: &str = "punctuation.definition.variable.powershell";
const BLOCK: &str = "meta.scriptblock.powershell";
const DOUBLE: &str = "string.quoted.double.powershell";
const INTERPOLATION: &str = "meta.embedded.substatement.powershell";
const BODY: &str = "interpolated.complex.source.powershell";

#[test]
fn requirements_remain_comments_and_using_directives_have_their_own_scopes() {
    let src = "#Requires -Version 7.2\nusing namespace System.IO";
    assert_eq!(
        captures(PowerShell, src),
        [("#Requires -Version 7.2", "comment"), ("using", "keyword"),]
    );
    let comment = "comment.line.powershell";
    let req = "meta.requires.powershell";
    let runs = stacks(PowerShell, src);
    assert!(runs.contains(&(
        "Requires ",
        vec![ROOT, comment, req, "keyword.control.requires.powershell"]
    )));
    assert!(runs.contains(&(
        "-Version",
        vec![ROOT, comment, req, "keyword.other.powershell"]
    )));
    assert!(runs.contains(&(
        "7.2",
        vec![ROOT, comment, req, "variable.parameter.powershell"]
    )));
    assert!(runs.contains(&("using", vec![ROOT, "keyword.control.using.powershell"])));
    assert!(runs.contains(&("System.IO", vec![ROOT, "variable.parameter.powershell"])));
}

#[test]
fn loop_sources_can_be_commands_and_assignments_can_span_lines() {
    let src = "foreach ($file in Get-ChildItem) { $a = $b = 1 +\n 2 }";
    assert_eq!(
        captures(PowerShell, src),
        [
            ("foreach", "keyword"),
            ("$file", "variable"),
            ("in", "keyword"),
            ("Get-ChildItem", "function"),
            ("$a", "variable"),
            ("$b = 1 +\n 2", "assignvalue"),
            ("$b", "variable"),
            ("1 +\n 2", "assignvalue"),
            ("1", "number"),
            ("+", "operator"),
            ("2", "number"),
        ]
    );
}

#[test]
fn a_pipeline_starts_a_new_command_after_each_pipe() {
    let src = "Get-Process |\r\n Where-Object { $_.CPU -GT 1 } | Select-Object -First 2";
    assert_eq!(
        captures(PowerShell, src),
        [
            ("Get-Process", "function"),
            ("Where-Object", "function"),
            ("$_", "variable"),
            ("CPU", "property"),
            ("-GT", "operator"),
            ("1", "number"),
            ("Select-Object", "function"),
            ("2", "number"),
        ]
    );
    let runs = stacks(PowerShell, src);
    assert!(runs.contains(&("Where-Object", vec![ROOT, CMDLET])));
    assert!(runs.contains(&(
        ".CPU",
        vec![ROOT, BLOCK, "support.variable.automatic.powershell", MEMBER]
    )));
    assert!(runs.contains(&(
        "-GT",
        vec![ROOT, BLOCK, "keyword.operator.comparison.powershell"]
    )));
    assert!(runs.contains(&("-First", vec![ROOT, "variable.parameter.powershell"])));
}

#[test]
fn commands_know_about_paths_and_leave_bare_arguments_alone() {
    let src = r".\build.ps1 -Verbose; git status | OUT-STRING; Write-Host if foo#bar # ok";
    assert_eq!(
        captures(PowerShell, src),
        [
            (r".\build.ps1", "function"),
            (";", "punctuation.delimiter"),
            ("git", "function"),
            ("OUT-STRING", "function"),
            (";", "punctuation.delimiter"),
            ("Write-Host", "function"),
            ("# ok", "comment"),
        ]
    );
    let runs = stacks(PowerShell, src);
    let commands: Vec<_> = runs
        .iter()
        .filter_map(|(text, stack)| (stack.last() == Some(&CMDLET)).then_some(*text))
        .collect();
    assert_eq!(commands, ["OUT-STRING", "Write-Host"]);
    assert_eq!(
        captures(PowerShell, "tool.exe --% $v -gt 1 # literal\nGet-Date"),
        [("tool.exe", "function"), ("Get-Date", "function"),]
    );
}

#[test]
fn scopes_distinguish_function_paths_drives_and_parameter_defaults() {
    let src = "  FuNcTiOn global:Say-Hi { param([int]$N = 1) return Get-Item -Path $env:HOME }";
    assert_eq!(
        captures(PowerShell, src),
        [
            ("FuNcTiOn", "keyword"),
            ("global:Say-Hi", "function"),
            ("param", "keyword"),
            ("int", "type"),
            ("$N", "variable"),
            ("1", "number"),
            ("return", "keyword"),
            ("Get-Item", "function"),
            ("$env:HOME", "variable"),
        ]
    );
    let header = "meta.function.powershell";
    let runs = stacks(PowerShell, src);
    assert_eq!(
        &runs[..6],
        [
            ("  ", vec![ROOT, header]),
            ("FuNcTiOn", vec![ROOT, header, "storage.type.powershell"]),
            (" ", vec![ROOT, header]),
            ("global", vec![ROOT, header, SCOPE]),
            (":", vec![ROOT, header]),
            (
                "Say-Hi",
                vec![ROOT, header, "entity.name.function.powershell"]
            ),
        ]
    );
    assert!(runs.contains(&(
        "env:",
        vec![ROOT, BLOCK, VARIABLE, "support.variable.drive.powershell"]
    )));
    assert!(runs.contains(&("HOME", vec![ROOT, BLOCK, VARIABLE])));
}

#[test]
fn interpolation_reenters_code_and_returns_to_the_string() {
    let src = r#""$($user.Name)""#;
    assert_eq!(
        captures(PowerShell, src),
        [(src, "string"), ("$user", "variable"), ("Name", "property"),]
    );
    let open = "punctuation.section.embedded.substatement.begin.powershell";
    assert_eq!(
        stacks(PowerShell, src),
        [
            (
                "\"",
                vec![
                    ROOT,
                    DOUBLE,
                    "punctuation.definition.string.begin.powershell"
                ]
            ),
            (
                "$",
                vec![
                    ROOT,
                    DOUBLE,
                    INTERPOLATION,
                    "keyword.other.substatement.powershell",
                    "punctuation.definition.substatement.powershell",
                    open
                ]
            ),
            (
                "(",
                vec![
                    ROOT,
                    DOUBLE,
                    INTERPOLATION,
                    "punctuation.section.group.begin.powershell",
                    open
                ]
            ),
            (
                "$",
                vec![ROOT, DOUBLE, INTERPOLATION, BODY, VARIABLE, SIGIL]
            ),
            ("user", vec![ROOT, DOUBLE, INTERPOLATION, BODY, VARIABLE]),
            (
                ".Name",
                vec![ROOT, DOUBLE, INTERPOLATION, BODY, VARIABLE, MEMBER]
            ),
            (
                ")",
                vec![
                    ROOT,
                    DOUBLE,
                    INTERPOLATION,
                    "punctuation.section.group.end.powershell",
                    "punctuation.section.embedded.substatement.end.powershell"
                ]
            ),
            (
                "\"",
                vec![ROOT, DOUBLE, "punctuation.definition.string.end.powershell"]
            ),
        ]
    );

    let src = r#""你好, ${script:name} $($user.Name.ToUpper()) $user.Literal""#;
    assert_eq!(
        captures(PowerShell, src),
        [
            (src, "string"),
            ("${script:name}", "variable"),
            ("$user", "variable"),
            ("Name", "property"),
            ("ToUpper", "function"),
            ("$user", "variable"),
        ]
    );
    assert!(stacks(PowerShell, src).contains(&("script", vec![ROOT, DOUBLE, VARIABLE, SCOPE])));
}

#[test]
fn type_specs_and_arrays_can_have_nested_and_coincident_captures() {
    let src = r#"[System.Math]::Round(1.25); [string[]]$names = @("a","b")"#;
    assert_eq!(
        captures(PowerShell, src),
        [
            ("System.Math", "type"),
            ("Round", "function"),
            ("1.25", "number"),
            (";", "punctuation.delimiter"),
            ("string[]", "type"),
            ("$names", "variable"),
            (r#"@("a","b")"#, "assignvalue"),
            (r#"@("a","b")"#, "array"),
            (r#""a""#, "string"),
            (",", "punctuation.delimiter"),
            (r#""b""#, "string"),
        ]
    );
    let array = "meta.group.array-expression.powershell";
    let runs = stacks(PowerShell, src);
    assert!(runs.contains(&("string", vec![ROOT, "storage.type.powershell"])));
    assert!(runs.contains(&("a", vec![ROOT, array, DOUBLE])));
    assert!(runs.contains(&(
        "@",
        vec![ROOT, array, "keyword.other.array.begin.powershell"]
    )));
}

#[test]
fn hashtables_attributes_and_assignments_have_separate_contexts() {
    let src = "[Parameter(Mandatory=$true)]$p = @{Count = 2MB; Name = 'file'}";
    assert_eq!(
        captures(PowerShell, src),
        [
            ("Parameter", "type"),
            ("$true", "variable"),
            ("$p", "variable"),
            ("@{Count = 2MB; Name = 'file'}", "assignvalue"),
            ("2MB", "number"),
            (";", "punctuation.delimiter"),
            ("'file'", "string"),
        ]
    );
    let runs = stacks(PowerShell, src);
    let attr = "meta.attribute.powershell";
    let hash = "meta.hashtable.powershell";
    let key = "meta.hashtable.assignment.powershell";
    assert!(runs.contains(&(
        "Mandatory",
        vec![ROOT, attr, "variable.parameter.attribute.powershell"]
    )));
    assert!(runs.contains(&("true", vec![ROOT, attr, "constant.language.powershell"])));
    assert!(runs.contains(&("Count", vec![ROOT, hash, key, VARIABLE])));
    assert!(runs.contains(&("MB", vec![ROOT, hash, "keyword.other.powershell"])));
}

#[test]
fn here_strings_end_at_the_left_margin_and_only_double_quotes_expand() {
    let literal = "@'\r\n$literal # not a comment\r\n'@";
    let expandable = "@\"\r\n $env:HOME `$literal $(Get-Date)\r\n \"@\r\n\"@";
    let src = format!("{literal}\r\n{expandable}\r\n<# $ignore #>\r\nGet-Date");
    assert_eq!(
        captures(PowerShell, &src),
        [
            (literal, "string"),
            (expandable, "string"),
            ("$env:HOME", "variable"),
            ("Get-Date", "function"),
            ("<# $ignore #>", "comment"),
            ("Get-Date", "function"),
        ]
    );
    let quote = "string.quoted.double.heredoc.powershell";
    let runs = stacks(PowerShell, &src);
    assert!(runs.contains(&(
        "`$",
        vec![ROOT, quote, "constant.character.escape.powershell"]
    )));
    assert!(runs.contains(&("Get-Date", vec![ROOT, quote, INTERPOLATION, BODY, CMDLET])));
    assert!(runs.contains(&(
        "#>",
        vec![
            ROOT,
            "comment.block.powershell",
            "punctuation.definition.comment.block.end.powershell"
        ]
    )));
}

#[test]
fn unfinished_and_deeply_nested_input_balances_both_projections() {
    for src in [
        "$n = @\"\n$($用户.Name + \"a ${braced".to_owned(),
        "$n = 1 `\r\n + 2 # tail\r\n<# unfinished".to_owned(),
        format!("{}$x{}", "$(".repeat(2048), ")".repeat(2048)),
    ] {
        assert!(!captures(PowerShell, &src).is_empty());
        assert!(!stacks(PowerShell, &src).is_empty());
    }
}
