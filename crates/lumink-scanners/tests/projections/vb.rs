use super::{captures, stacks};
use lumink_scanners::vb::VisualBasic;

fn local_scopes(source: &str) -> Vec<(&str, Vec<&'static str>)> {
    let mut runs = stacks(VisualBasic, source);
    for (_, scopes) in &mut runs {
        assert_eq!(scopes.remove(0), "source.asp.vb.net");
    }
    runs
}

#[test]
fn declarations_and_invoked_members_keep_overlapping_captures() {
    let source =
        "Public Class Demo\r\nPublic Sub New()\r\nMe.Run(arg:=Nothing)\r\nEnd Sub\r\nEnd Class";
    assert_eq!(
        captures(VisualBasic, source),
        [
            ("Public", "keyword"),
            ("Class", "keyword"),
            ("Demo", "type"),
            ("Public", "keyword"),
            ("Sub", "keyword"),
            ("New", "constructor"),
            ("New", "keyword"),
            ("(", "punctuation.bracket"),
            (")", "punctuation.bracket"),
            ("Me", "variable.special"),
            (".", "punctuation.delimiter"),
            ("Run", "function"),
            ("Run", "property"),
            ("(", "punctuation.bracket"),
            ("arg", "variable.parameter"),
            (":=", "operator"),
            ("Nothing", "constant.builtin"),
            (")", "punctuation.bracket"),
            ("End", "keyword"),
            ("Sub", "keyword"),
            ("End", "keyword"),
            ("Class", "keyword")
        ]
    );
}

#[test]
fn attributes_generics_and_enum_members_keep_their_own_name_roles() {
    let source = "<Obsolete>\nClass Box(Of T)\nProperty Value As T\nEnd Class\nEnum Color\nRed = 1\nEnd Enum";
    assert_eq!(
        captures(VisualBasic, source),
        [
            ("<", "operator"),
            ("<", "punctuation.bracket"),
            ("Obsolete", "attribute"),
            (">", "operator"),
            (">", "punctuation.bracket"),
            ("Class", "keyword"),
            ("Box", "type"),
            ("(", "punctuation.bracket"),
            ("Of", "keyword"),
            ("T", "type"),
            (")", "punctuation.bracket"),
            ("Property", "keyword"),
            ("Value", "property"),
            ("As", "keyword"),
            ("End", "keyword"),
            ("Class", "keyword"),
            ("Enum", "keyword"),
            ("Color", "type"),
            ("Red", "constant"),
            ("=", "operator"),
            ("1", "number"),
            ("End", "keyword"),
            ("Enum", "keyword"),
        ]
    );
}

#[test]
fn case_folding_and_explicit_continuation_preserve_original_spelling() {
    let source =
        "fUnCtIoN _\r\n  Echo( _\r\n    ByVal [Class] As sTrInG) As String\r\nEnd Function";
    assert_eq!(
        captures(VisualBasic, source),
        [
            ("fUnCtIoN", "keyword"),
            ("Echo", "function"),
            ("(", "punctuation.bracket"),
            ("ByVal", "keyword"),
            ("[Class]", "variable.parameter"),
            ("As", "keyword"),
            ("sTrInG", "type.builtin"),
            (")", "punctuation.bracket"),
            ("As", "keyword"),
            ("String", "type.builtin"),
            ("End", "keyword"),
            ("Function", "keyword")
        ]
    );
}

#[test]
fn interpolations_keep_escaped_braces_and_format_text_out_of_the_expression() {
    let literal = r#"$"{{{who.ToUpper()}}} {42,4:N2}""#;
    assert_eq!(
        captures(VisualBasic, literal),
        [
            (literal, "string"),
            ("{", "punctuation.bracket"),
            (".", "punctuation.delimiter"),
            ("ToUpper", "function"),
            ("ToUpper", "property"),
            ("(", "punctuation.bracket"),
            (")", "punctuation.bracket"),
            ("}", "punctuation.bracket"),
            ("{", "punctuation.bracket"),
            ("42", "number"),
            (",", "punctuation.delimiter"),
            ("4", "number"),
            (":", "punctuation.delimiter"),
            ("N2", "string.special"),
            ("}", "punctuation.bracket"),
        ]
    );
    let path = local_scopes(r#"$"{F(42)}""#);
    assert!(path.contains(&(
        "42",
        vec![
            "string.quoted.double.asp",
            "meta.round-brackets",
            "constant.numeric.asp"
        ]
    )));
}

#[test]
fn rem_directives_dates_and_numbers_respect_word_and_line_boundaries() {
    let source = concat!(
        "#If DEBUG Then\r\n",
        "Dim somREM = &HFFUI + &B1_000UL + &O77S + 1.5E-2D\r\n",
        "Dim REM2 = #2/3/2025 12:30 PM# : rEm 温度\r\n",
        "Dim [If] = \"é\"C ' µ\r\n",
        "#End If",
    );
    assert_eq!(
        captures(VisualBasic, source),
        [
            ("#If DEBUG Then", "preproc"),
            ("Dim", "keyword"),
            ("=", "operator"),
            ("&HFFUI", "number"),
            ("+", "operator"),
            ("&B1_000UL", "number"),
            ("+", "operator"),
            ("&O77S", "number"),
            ("+", "operator"),
            ("1.5E-2D", "number"),
            ("Dim", "keyword"),
            ("=", "operator"),
            ("#2/3/2025 12:30 PM#", "string.special"),
            (":", "punctuation.delimiter"),
            ("rEm 温度", "comment"),
            ("Dim", "keyword"),
            ("=", "operator"),
            ("\"é\"C", "string"),
            ("' µ", "comment"),
            ("#End If", "preproc"),
        ]
    );
    assert_eq!(
        local_scopes("#If DEBUG Then\n#End If"),
        [
            ("#", vec![]),
            ("If", vec!["keyword.control.asp"]),
            (" DEBUG ", vec![]),
            ("Then", vec!["keyword.control.asp"]),
            ("#", vec![]),
            ("End If", vec!["keyword.control.asp"]),
        ]
    );
}

#[test]
fn textmate_distinguishes_a_signature_from_a_call_and_its_arguments() {
    let function = "meta.function.asp";
    let indent = "meta.leading-space";
    let round = "meta.round-brackets";
    let string = "string.quoted.double.asp";
    let source =
        "Function Echo(x As String) As String\r\n    Console.WriteLine(\"hi\", 42)\r\nEnd Function";
    assert_eq!(
        local_scopes(source),
        [
            ("Function", vec![function, "storage.type.function.asp"]),
            (" ", vec![function]),
            ("Echo", vec![function, "entity.name.function.asp"]),
            ("(", vec![function, "punctuation.definition.parameters.asp"]),
            (
                "x As String",
                vec![function, "variable.parameter.function.asp"]
            ),
            (")", vec![function, "punctuation.definition.parameters.asp"]),
            (" As String", vec![function]),
            ("  ", vec![indent, "meta.odd-tab.spaces"]),
            ("  ", vec![indent, "meta.even-tab.spaces"]),
            ("Console.", vec![]),
            (
                "WriteLine",
                vec!["support.function.asp", "entity.name.function.asp"]
            ),
            (
                "(",
                vec![round, "punctuation.section.round-brackets.begin.asp"]
            ),
            (
                "\"",
                vec![round, string, "punctuation.definition.string.begin.asp"]
            ),
            ("hi", vec![round, string]),
            (
                "\"",
                vec![round, string, "punctuation.definition.string.end.asp"]
            ),
            (", ", vec![round]),
            ("42", vec![round, "constant.numeric.asp"]),
            (
                ")",
                vec![round, "punctuation.section.round-brackets.end.asp"]
            ),
            ("End Function", vec!["storage.type.asp"]),
        ]
    );
}

#[test]
fn doubled_quotes_do_not_split_a_string_and_rem_is_a_single_comment() {
    let dim = "variable.other.dim.asp";
    let string = "string.quoted.double.asp";
    let comment = "comment.line.apostrophe.asp";
    assert_eq!(
        local_scopes("Dim s = \"a\"\"b\"\nREM hi\n&H1AUI"),
        [
            ("Dim", vec![dim, "storage.type.asp"]),
            (" ", vec![dim]),
            ("s", vec![dim, "variable.other.bfeac.asp"]),
            (" ", vec![dim]),
            ("=", vec!["keyword.operator.js"]),
            (" ", vec![]),
            (
                "\"",
                vec![string, "punctuation.definition.string.begin.asp"]
            ),
            ("a", vec![string]),
            (
                "\"\"",
                vec![string, "constant.character.escape.apostrophe.asp"]
            ),
            ("b", vec![string]),
            ("\"", vec![string, "punctuation.definition.string.end.asp"]),
            ("REM", vec![comment, "punctuation.definition.comment.asp"]),
            (" hi", vec![comment]),
            ("&H1AUI", vec!["constant.numeric.asp"]),
        ]
    );
}

#[test]
fn interrupted_headers_and_nested_expressions_always_finish() {
    for source in [
        "Function f(:\nFunction f(",
        "Sub M(x As String)\r\nDim y = $\"{If(x, $\"{Foo(\"é\")}\", 2):N2}\"",
        "<Obsolete(\"古い\")> Public Function T(Of U)(x As List(Of U)) As U",
        "#If DEBUG Then\r\n Dim d = #1/2/2025# : rem 😀",
    ] {
        for end in source.char_indices().map(|(i, _)| i).chain([source.len()]) {
            let part = &source[..end];
            captures(VisualBasic, part);
            assert_eq!(
                local_scopes(part)
                    .into_iter()
                    .map(|(text, _)| text)
                    .collect::<String>(),
                part.replace(['\r', '\n'], "")
            );
        }
    }
    let nested = "$\"{".repeat(2048);
    captures(VisualBasic, &nested);
    local_scopes(&nested);
}
