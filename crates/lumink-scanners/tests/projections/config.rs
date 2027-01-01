use super::{captures, stacks};
use lumink_core::{
    InvalidOutput, Language, Mode, SyntaxMode, tokenize_semantic, tokenize_with_syntax,
};
use lumink_scanners::{dotenv::Dotenv, ini::Ini};

#[test]
fn bare_interpolations_separate_text_from_variable_names() {
    assert_eq!(
        captures(Dotenv, "A=前/${B}/$C.txt\nD=$E"),
        [
            ("A", "variable"),
            ("=", "operator"),
            ("前/", "string"),
            ("${B}", "embedded"),
            ("${B}", "embedded"),
            ("${", "punctuation.special"),
            ("B", "variable"),
            ("}", "punctuation.bracket"),
            ("}", "punctuation.special"),
            ("/", "string"),
            ("$", "operator"),
            ("$", "punctuation.special"),
            ("C", "variable"),
            (".txt", "string"),
            ("D", "variable"),
            ("=", "operator"),
            ("$", "operator"),
            ("$", "punctuation.special"),
            ("E", "variable"),
        ]
    );
}

#[test]
fn adjacent_interpolations_keep_their_own_delimiters() {
    let src = r#"KEY="${A}${B}""#;
    assert_eq!(
        captures(Dotenv, src),
        [
            ("KEY", "variable"),
            ("=", "operator"),
            (r#""${A}${B}""#, "string"),
            ("${A}", "embedded"),
            ("${A}", "embedded"),
            ("${", "punctuation.special"),
            ("A", "variable"),
            ("}", "punctuation.bracket"),
            ("}", "punctuation.special"),
            ("${B}", "embedded"),
            ("${B}", "embedded"),
            ("${", "punctuation.special"),
            ("B", "variable"),
            ("}", "punctuation.bracket"),
            ("}", "punctuation.special"),
        ]
    );

    // The editor vocabulary applies separately to each substitution, even
    // when a reference grammar matches greedily up to the last brace.
    let root = "source.dotenv";
    let value = "property.value.dotenv";
    let quoted = "string.quoted.double.dotenv";
    let begin = "keyword.interpolation.begin.dotenv";
    let name = "variable.interpolation.dotenv";
    let end = "keyword.interpolation.end.dotenv";
    assert_eq!(
        stacks(Dotenv, src),
        [
            ("KEY", vec![root, "variable.key.dotenv"]),
            ("=", vec![root, "keyword.operator.assignment.dotenv"]),
            ("\"", vec![root, value, quoted]),
            ("${", vec![root, value, quoted, begin]),
            ("A", vec![root, value, quoted, name]),
            ("}", vec![root, value, quoted, end]),
            ("${", vec![root, value, quoted, begin]),
            ("B", vec![root, value, quoted, name]),
            ("}", vec![root, value, quoted, end]),
            ("\"", vec![root, value, quoted]),
        ]
    );
}

#[test]
fn ini_sections_strings_and_comments_preserve_their_parent_scopes() {
    let src = "[服务]\r\npath=\"${HOME}#1\" ; hi";
    assert_eq!(
        captures(Ini, src),
        [
            ("[", "punctuation.bracket"),
            ("服务", "type"),
            ("]", "punctuation.bracket"),
            ("path", "property"),
            ("=", "operator"),
            (r#""${HOME}#1""#, "string"),
            ("; hi", "comment")
        ]
    );
    let root = "source.ini";
    let title = "entity.name.section.group-title.ini";
    let bracket = "punctuation.definition.entity.ini";
    let quoted = "string.quoted.double.ini";
    let comment = "comment.line.semicolon.ini";
    assert_eq!(
        stacks(Ini, src),
        [
            ("[", vec![root, title, bracket]),
            ("服务", vec![root, title]),
            ("]", vec![root, title, bracket]),
            ("path", vec![root, "keyword.other.definition.ini"]),
            ("=", vec![root, "punctuation.separator.key-value.ini"]),
            (
                "\"",
                vec![root, quoted, "punctuation.definition.string.begin.ini"]
            ),
            ("${HOME}#1", vec![root, quoted]),
            (
                "\"",
                vec![root, quoted, "punctuation.definition.string.end.ini"]
            ),
            (" ", vec![root]),
            (
                ";",
                vec![root, comment, "punctuation.definition.comment.ini"]
            ),
            (" hi", vec![root, comment]),
        ]
    );
}

#[test]
fn escapes_and_literal_quotes_suppress_interpolation_and_comments() {
    let src = r#"export NAME="早安 # \"\${IGNORED} $USER" # end
X='${LITERAL} # text'
Y=${A}/$B\#x"#;
    let tokens = captures(Dotenv, src);
    assert!(tokens.contains(&("export", "keyword")));
    let escapes: Vec<_> = tokens
        .iter()
        .filter(|(_, kind)| *kind == "string.escape")
        .map(|&(s, _)| s)
        .collect();
    assert_eq!(escapes, [r#"\""#, r"\$", r"\#"]);
    let runs = stacks(Dotenv, src);
    let mut variables = Vec::new();
    let mut comments = Vec::new();
    for (text, path) in runs {
        match path.last().copied() {
            Some("variable.interpolation.dotenv") => variables.push(text),
            Some("comment.line.dotenv") => comments.push(text),
            _ => {}
        }
    }
    assert_eq!(variables, ["USER", "A", "B"]);
    assert_eq!(comments, ["# end"]);
}

#[test]
fn malformed_references_and_escapes_stay_in_their_bare_fragments() {
    let source = r"K=\$literal${unfinished$OK\🦀tail";
    super::check_prefixes(Dotenv, source);
    assert_eq!(
        captures(Dotenv, source),
        [
            ("K", "variable"),
            ("=", "operator"),
            (r"\$literal${unfinished", "string"),
            (r"\$", "string.escape"),
            ("$", "operator"),
            ("$", "punctuation.special"),
            ("OK", "variable"),
            (r"\🦀tail", "string"),
            (r"\🦀", "string.escape"),
        ]
    );
    assert_eq!(
        captures(Dotenv, "K=${unfinished")[2],
        ("${unfinished", "constant")
    );
}

#[test]
fn escaped_bytes_preserve_quote_and_comment_boundaries() {
    let source = concat!(
        "\u{feff}\r\n\n",
        r#"A="一\🦀\"two\\" # end"#,
        "\r\r",
        r#"B=a\#b\\# comment"#,
        "\n",
        r#"C="尾\"#,
    );
    assert_eq!(
        captures(Dotenv, source),
        [
            ("A", "variable"),
            ("=", "operator"),
            (r#""一\🦀\"two\\""#, "string"),
            (r"\🦀", "string.escape"),
            (r#"\""#, "string.escape"),
            (r"\\", "string.escape"),
            ("# end", "comment"),
            ("B", "variable"),
            ("=", "operator"),
            (r"a\#b\\", "constant"),
            (r"\#", "string.escape"),
            (r"\\", "string.escape"),
            ("# comment", "comment"),
            ("C", "variable"),
            ("=", "operator"),
            (r#""尾\"#, "string"),
        ]
    );
}

#[test]
fn key_and_variable_rules_survive_block_boundaries() {
    for len in [1, 15, 16, 17, 31, 32, 33] {
        let name = "a".repeat(len);
        let key = format!("{name}.服务-2");
        let source = format!("  export\t{key}\t = \t${{{name}}}# end");
        let tokens = captures(Dotenv, &source);
        assert_eq!(tokens[0], ("export", "keyword"));
        assert_eq!(tokens[1], (key.as_str(), "variable"));
        assert_eq!(tokens.last(), Some(&("# end", "comment")));
        let runs = stacks(Dotenv, &source);
        let variables: Vec<_> = runs
            .iter()
            .filter(|(_, path)| path.last() == Some(&"variable.interpolation.dotenv"))
            .map(|(text, _)| *text)
            .collect();
        assert_eq!(variables, [name.as_str()]);
    }
}

#[test]
fn incomplete_assignments_do_not_emit_partial_keys_or_exports() {
    for input in ["export\t", "export =1", "export A B=1", "a.中?=1", "KEY\t"] {
        assert!(captures(Dotenv, input).is_empty(), "{input:?}");
    }
    assert_eq!(captures(Dotenv, "export=1")[0], ("export", "variable"));
    assert_eq!(captures(Ini, "服务-A.1=1")[0], ("服务-A.1", "property"));
}

#[test]
fn bare_delimiters_distinguish_dialects_and_skip_escaped_markers() {
    let source = r"KEY=123456789012345\#中;tail# end";
    let ini = captures(Ini, source);
    assert!(ini.contains(&(r"123456789012345\#中", "string")));
    assert!(ini.contains(&(";tail# end", "comment")));
    let env = captures(Dotenv, source);
    assert!(env.contains(&(r"123456789012345\#中;tail", "constant")));
    assert!(env.contains(&("# end", "comment")));
}

#[test]
fn scalar_classification_checks_the_entire_unquoted_value() {
    let input = "export PORT = 8080# local\rRATE=-2.5\nENABLED=true\nIP=127.0.0.1\nDATE=2026-01-01";
    let zed = captures(Dotenv, input);
    for expected in [
        ("8080", "number"),
        ("-2.5", "number"),
        ("true", "boolean"),
        ("127.0.0.1", "constant"),
        ("2026-01-01", "constant"),
        ("# local", "comment"),
    ] {
        assert!(zed.contains(&expected), "{expected:?}");
    }
    let numbers: Vec<_> = stacks(Dotenv, input)
        .into_iter()
        .filter(|(_, path)| path.last() == Some(&"constant.numeric.dotenv"))
        .map(|(text, _)| text)
        .collect();
    assert_eq!(numbers, ["8080", "-2.5"]);
    assert!(captures(Ini, "port=8080").contains(&("8080", "string")));
    for value in ["+", "-.", ".1", "1.", "1..0", "1e3", "3_2"] {
        assert!(captures(Dotenv, &format!("K={value}")).contains(&(value, "constant")));
    }
}

#[test]
fn recovery_stops_at_a_line_break_and_keeps_absolute_utf8_offsets() {
    let source = "\u{feff}BAD=\"🦀${BROKEN${GOOD}\r\nNEXT=${OK}\rY=${THIRD}";
    let mut language = Dotenv;
    let doc =
        tokenize_with_syntax(&mut language, source, Mode::Combined, SyntaxMode::Vscode).unwrap();
    let mut variables = Vec::new();
    for (range, stack) in doc.vscode_syntax().unwrap().runs() {
        let bytes = range.start as usize..range.end as usize;
        assert!(!source[bytes.clone()].contains(['\r', '\n']));
        if stack.leaf() == Some("variable.interpolation.dotenv") {
            variables.push(bytes);
        }
    }
    assert_eq!(
        variables,
        ["GOOD", "OK", "THIRD"].map(|name| {
            let start = source.find(&format!("${{{name}}}")).unwrap() + 2;
            start..start + name.len()
        })
    );
}

#[test]
fn modes_and_incomplete_input_are_safe_for_both_projections() {
    fn check(mut language: impl Language<Error = InvalidOutput>) {
        for syntax in [SyntaxMode::Vscode, SyntaxMode::Zed] {
            for src in [
                "",
                " ",
                "=",
                "A=",
                "K='",
                "K=\"\\",
                "[",
                "[]",
                "[$",
                "#",
                "X=\\🦀",
                "X=${🦀}",
                "X=$",
                "X=${",
                "X=${}",
                "X=${0}",
                "x=\\\r\n#",
            ] {
                let doc = tokenize_with_syntax(&mut language, src, Mode::Combined, syntax).unwrap();
                assert!(doc.semantic_tokens().is_empty());
            }
            assert!(
                tokenize_with_syntax(&mut language, "K=x", Mode::SemanticOnly, syntax).is_err()
            );
        }
        assert!(matches!(
            language.collect_semantic_tokens("K=x"),
            Err(InvalidOutput::UnsupportedMode(Mode::SemanticOnly))
        ));
        assert!(tokenize_semantic(&mut language, "K=x").is_err());
    }
    check(Dotenv);
    check(Ini);
}

#[test]
fn dotenv_multiline_values_preserve_quotes_expansions_and_the_next_key() {
    let src = "CAPTION=\"été\r\n# $PORT\r\n\\\"fin\\\"\" # shown\nRAW='a\n$NAME'\nNEXT=3";
    super::check_prefixes(Dotenv, src);
    let tokens = captures(Dotenv, src);
    assert!(tokens.contains(&("\"été\r\n# $PORT\r\n\\\"fin\\\"\"", "string")));
    assert!(tokens.contains(&("'a\n$NAME'", "string")));
    assert!(tokens.contains(&("# shown", "comment")));
    assert!(tokens.contains(&("NEXT", "variable")));
    let runs = stacks(Dotenv, src);
    let root = "source.dotenv";
    let value = "property.value.dotenv";
    let double = "string.quoted.double.dotenv";
    assert!(runs.contains(&("# ", vec![root, value, double])));
    assert!(runs.contains(&(
        "PORT",
        vec![root, value, double, "variable.interpolation.dotenv"]
    )));
    assert!(runs.contains(&("$NAME'", vec![root, value, "string.quoted.single.dotenv"])));
    assert!(runs.contains(&("NEXT", vec![root, "variable.key.dotenv"])));
}

#[test]
fn unclosed_config_values_do_not_hide_subsequent_assignments() {
    let src = "A=\"missing\nB=\"closed\"\nC=2";
    assert!(captures(Dotenv, src).contains(&("B", "variable")));
    assert!(captures(Ini, "A=\"open\nB=tail\"").contains(&("B", "property")));
    assert!(captures(Dotenv, "A=it's\nB=users'").contains(&("B", "variable")));
}
