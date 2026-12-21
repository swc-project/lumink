//! Recovery is evaluated by the usable ranges and bindings around an edit.

use lumink_core::{Language, Mode, SyntaxMode, tokenize, tokenize_semantic, tokenize_with_syntax};
use lumink_language_go::Go;
use lumink_parser_go::span_text;

#[test]
fn syntax_errors_preserve_package_and_resume_at_the_next_declaration() {
    let source = "package 示例\r\nfunc f( {\r\nvar 结果=42 // 🙂\r\nvar s = `甲\r\n乙`";
    let document = tokenize_semantic(&mut Go, source).unwrap();
    let tokens: Vec<_> = document
        .semantic_tokens()
        .iter()
        .map(|token| {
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
            ("示例", "namespace"),
            ("func", "keyword"),
            ("f", "variable"),
            ("var", "keyword"),
            ("结果", "variable"),
            ("42", "number"),
            ("// 🙂", "comment"),
            ("var", "keyword"),
            ("s", "variable"),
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

// Removing the bad region must not change any other token, including
// binding modifiers and the UTF-8 ranges of declarations on either side.
fn assert_isolated(prefix: &str, damaged: &str, suffix: &str) {
    let source = format!("{prefix}{damaged}{suffix}");
    let blank = format!("{prefix}{}{suffix}", " ".repeat(damaged.len()));
    let expected = Go.collect_semantic_tokens(&blank).unwrap();
    let semantic = Go.collect_semantic_tokens(&source).unwrap();
    let outside: Vec<_> = semantic
        .iter()
        .copied()
        .filter(|token| {
            token.range.end as usize <= prefix.len()
                || token.range.start as usize >= prefix.len() + damaged.len()
        })
        .collect();
    assert_eq!(outside, expected, "{damaged:?}");
    assert!(
        semantic
            .windows(2)
            .all(|w| w[0].range.end <= w[1].range.start)
    );
    for token in &semantic {
        assert!(!span_text(&source, token.range).is_empty());
    }
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        for mode in [Mode::SyntaxOnly, Mode::Combined] {
            let doc = tokenize_with_syntax(&mut Go, &source, mode, syntax).unwrap();
            if mode == Mode::SyntaxOnly {
                assert!(doc.semantic_tokens().is_empty());
            } else {
                assert_eq!(doc.semantic_tokens(), semantic);
            }
            if let Some(vscode) = doc.vscode_syntax() {
                let mut end = 0;
                for (range, _) in vscode.runs() {
                    assert!(range.start >= end);
                    assert!(source[end as usize..range.start as usize].trim().is_empty());
                    assert!(!span_text(&source, range).is_empty());
                    end = range.end;
                }
                assert_eq!(end as usize, source.len());
            }
        }
    }
}

#[test]
fn failed_declarations_do_not_shadow_builtins_or_erase_other_bindings() {
    for damaged in [
        "var len = \"半",
        "var len = '字",
        "var len = `未完成",
        "var len = 0x",
        "var len = 🙂",
        r#"var len = "\你""#,
        "/* 未完成",
        "type len[T any] struct { 值",
        "func len( {",
        "func len() { x := 1",
        "var len =",
    ] {
        assert_isolated(
            "package 示例\ntype List []int\n",
            damaged,
            "\nfunc 正常(xs List) int { return len(xs) }",
        );
    }
}

#[test]
fn broken_local_declarations_do_not_leak_through_blocks_or_switch_clauses() {
    for damaged in [
        "len :=",
        "var len = 0b102",
        "len := f(",
        "if len := 0; { (+ }",
        "len := \"字",
    ] {
        assert_isolated(
            "package p\nfunc size(xs []string) int {\n",
            damaged,
            "\n n := len(xs)\n return n\n}",
        );
    }
    assert_isolated(
        "package p\nfunc f(xs []int) {switch {case true: ",
        "len := (",
        "\n default: println(len(xs)) } }",
    );
}

#[test]
fn an_unclosed_nested_block_cannot_consume_the_next_function_or_method() {
    for suffix in [
        "\nfunc Good(xs List) int { return len(xs) }",
        "\nfunc (xs List) Good() int { return len(xs) }",
    ] {
        assert_isolated(
            "package 示例\ntype List []int\n",
            "func len() { if true { x := (",
            suffix,
        );
    }
}

#[test]
fn unfinished_trailing_comments_keep_the_preceding_declaration() {
    assert_isolated(
        "package p\nconst N = 42 ",
        "/* まだ",
        "\nfunc f() int { return N }",
    );
}

#[test]
fn deeply_nested_expressions_still_highlight_in_both_modes() {
    let nested = format!(
        "package p\nvar x = {}1{}",
        "(".repeat(10000),
        ")".repeat(10000)
    );
    for mode in [Mode::SyntaxOnly, Mode::Combined] {
        tokenize(&mut Go, &nested, mode).unwrap();
    }
}

#[test]
fn both_modes_highlight_every_utf8_prefix_of_a_generic_function() {
    let source = "package 示例\nfunc F[T any](xs []T) T { /*🙂*/ x := xs[0]; if true { println(\"字\") }; return x }";
    for end in source.char_indices().map(|(i, _)| i).chain([source.len()]) {
        let prefix = &source[..end];
        for mode in [Mode::SyntaxOnly, Mode::Combined] {
            tokenize(&mut Go, prefix, mode).unwrap();
        }
    }
}
