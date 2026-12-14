//! Lexical highlighting and scanner diagnostics for malformed source.

use lumink_core::{Language, Mode, tokenize_semantic};
use lumink_language_go::{Go, GoError};

#[test]
fn syntax_errors_preserve_lexical_tokens_across_the_file() {
    let source = "package 示例\r\nfunc f( {\r\nvar 结果=42 // 🙂\r\nvar s = `甲\r\n乙`";
    assert!(gosyn::parse_source(source).is_err());
    let document = tokenize_semantic(&mut Go, source).unwrap();
    let tokens: Vec<_> = document
        .semantic_tokens()
        .iter()
        .map(|token| {
            assert_eq!(token.modifiers, 0);
            let text = &source[token.range.start as usize..token.range.end as usize];
            (
                text,
                document.metadata().legend.token_types[token.kind.0 as usize],
            )
        })
        .collect();
    assert_eq!(
        tokens,
        [
            ("package", "keyword"),
            ("示例", "variable"),
            ("func", "keyword"),
            ("f", "variable"),
            ("var", "keyword"),
            ("结果", "variable"),
            ("=", "operator"),
            ("42", "number"),
            ("// 🙂", "comment"),
            ("var", "keyword"),
            ("s", "variable"),
            ("=", "operator"),
            ("`甲", "string"),
            ("乙`", "string"),
        ]
    );
}

#[test]
fn incomplete_declarations_still_highlight_the_last_line() {
    let fixture = include_str!("../inputs/workqueue.go");
    for (tail, last) in [
        ("func incomplete(", "incomplete"),
        ("func", "func"),
        ("func /* 未完成 */", "/* 未完成 */"),
    ] {
        let source = format!("{fixture}\n{tail}");
        let tokens = Go.collect_semantic_tokens(&source).unwrap();
        let range = &tokens.last().unwrap().range;
        assert_eq!(&source[range.start as usize..range.end as usize], last);
    }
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
            Go.collect_tokens(&source, Mode::SemanticOnly),
            Go.collect_tokens(&source, Mode::SyntaxOnly),
            Go.collect_vscode_tokens(&source, Mode::SyntaxOnly).unwrap(),
            Go.collect_tokens(&source, Mode::Combined),
            Go.collect_vscode_tokens(&source, Mode::Combined).unwrap(),
        ] {
            let Err(GoError::Lexical(actual)) = result else {
                panic!("expected a lexical error for {tail:?}");
            };
            assert_eq!(actual, expected, "{tail:?}");
        }
    }
}
