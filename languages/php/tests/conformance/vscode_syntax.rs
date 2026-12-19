use std::fmt::Write;

use lumink_core::{Mode, SyntaxMode, tokenize_with_syntax};
use lumink_language_php::Php;

fn compare(source: &str, reference: &str) -> String {
    let metadata: serde_json::Value = serde_json::from_str(
        reference
            .lines()
            .next()
            .unwrap()
            .strip_prefix("# ")
            .unwrap(),
    )
    .unwrap();
    assert_eq!(metadata["source"]["byteLength"], source.len());
    assert_eq!(metadata["rootScope"], "text.html.php");
    let mut runs = lumink_test_support::textmate::parse(source, reference).unwrap();
    // The PHP adapter projects the PHP scopes of multi-language TextMate stacks.
    for run in &mut runs {
        run.scopes.retain(|scope| scope.ends_with(".php"));
        assert!(!run.scopes.is_empty());
    }
    let document =
        tokenize_with_syntax(&mut Php, source, Mode::Combined, SyntaxMode::Vscode).unwrap();
    assert!(document.semantic_tokens().is_empty());
    assert!(
        document
            .vscode_syntax()
            .unwrap()
            .runs()
            .all(|(_, scopes)| scopes.iter_rev().all(|scope| scope.ends_with(".php")))
    );
    let mut report = String::new();
    for diff in lumink_test_support::textmate::differences(&document, &runs) {
        writeln!(
            report,
            "{}..{} {:?}\n  reference: {:?}\n  native:    {:?}",
            diff.range.start,
            diff.range.end,
            &source[diff.range.clone()],
            diff.expected,
            diff.actual
        )
        .unwrap();
    }
    report
}

#[test]
fn complete_native_stacks_for_each_input() {
    for group in ["", "syntax"] {
        for input in
            lumink_test_support::fixtures::inputs(env!("CARGO_MANIFEST_DIR"), group, &["php"])
        {
            let report = compare(&input.source, &input.read("textmate", "tsv"));
            let name = input.name.trim_end_matches(".php");
            let snapshot = format!("{}_vscode_differences", name.replace('/', "_"));
            if !report.is_empty()
                || input
                    .snapshot("lumink", "snap")
                    .with_file_name(format!("{snapshot}.snap"))
                    .exists()
            {
                lumink_test_support::assert_snapshot!(snapshot, report);
            }
        }
    }
}

#[test]
fn incomplete_constructors_contain_the_last_argument() {
    let source = "<?php new T((fn($a) => 1)((fn($";
    let document =
        tokenize_with_syntax(&mut Php, source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap();
    let (_, scopes) = document.vscode_syntax().unwrap().runs().last().unwrap();
    assert_eq!(
        scopes
            .iter_rev()
            .filter(|s| *s == "meta.function-call.php")
            .count(),
        2
    );
}
