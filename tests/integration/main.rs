mod embedded;

use std::{path::Path, process::Command};

use lumink_core::{Mode, SyntaxMode, tokenize_with_syntax};
use lumink_language_rust::{Rust, RustSession};

#[test]
fn reused_session_matches_fresh_analysis_after_edits() {
    let sample = include_str!("../languages/rust/inputs/examples/realistic.rs");
    let mut session = RustSession::default();
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        for source in [
            sample,
            "fn double(x: u32) -> u32 { x * 2 }\nfn f() { double(1); }",
            "fn f() { double(1); }",
            "fn f() { let double = 1; double",
            "",
            "/// 😀\r\nfn 名称(mut 值: i32) { 值 += 1; }\r\n",
            sample,
        ] {
            let expected = tokenize_with_syntax(&mut Rust, source, Mode::Combined, syntax).unwrap();
            let actual =
                tokenize_with_syntax(&mut session, source, Mode::Combined, syntax).unwrap();
            assert_eq!(actual.semantic_tokens(), expected.semantic_tokens());
            assert_eq!(actual.captures(), expected.captures());
            if let Some(scopes) = expected.vscode_syntax() {
                assert!(actual.vscode_syntax().unwrap().runs().eq(scopes.runs()));
            }
        }
        session.reset();
    }
}

#[test]
fn javascript_consumers() {
    let result = Command::new("node")
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap())
        .args([
            "--test",
            "packages/codemirror/*.test.js",
            ".github/scripts/*.test.mjs",
        ])
        .output()
        .expect("Node.js is required for JavaScript tests");
    assert!(
        result.status.success(),
        "JavaScript tests failed. Install the CodeMirror dependencies with `npm ci --prefix packages/codemirror --ignore-scripts` if missing.\n{}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
}
