//! Native parser errors for malformed source.

use lumink_core::{Language, Mode};
use lumink_language_go::{Go, GoError};

#[test]
fn malformed_files_report_native_parse_or_lexical_errors() {
    assert!(matches!(
        Go.collect_tokens("package broken\nfunc f( {", Mode::Combined),
        Err(GoError::Parse(_))
    ));
    assert!(matches!(
        Go.collect_tokens("package broken\nvar s = \"unfinished", Mode::Combined),
        Err(GoError::Lexical(_))
    ));
    assert!(matches!(
        Go.collect_semantic_tokens("package broken\nfunc f( {"),
        Err(GoError::Parse(_))
    ));
    assert!(matches!(
        Go.collect_semantic_tokens("package broken\nfunc f( {\nvar s = \"unfinished"),
        Err(GoError::Lexical(_))
    ));
}

#[test]
fn lexical_errors_preserve_native_diagnostics_even_after_syntax_errors() {
    let fixture = include_str!("../inputs/workqueue.go");
    for tail in [
        "var s = \"",
        "/* unfinished",
        "func f( {\nvar s = \"",
        "package q\nvar x = 0x",
    ] {
        let source = format!("{fixture}\n{tail}");
        let expected = gosyn::tokenize_source(&source).unwrap_err().to_string();
        for result in [
            Go.collect_tokens(&source, Mode::Standalone),
            Go.collect_tokens(&source, Mode::Combined),
            Go.collect_vscode_tokens(&source).unwrap(),
        ] {
            let Err(GoError::Lexical(actual)) = result else {
                panic!("expected a lexical error for {tail:?}");
            };
            assert_eq!(actual, expected, "{tail:?}");
        }
    }
}
