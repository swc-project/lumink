use std::{fs, path::Path};

use lumink_core::{
    Language, Mode, PositionEncoding, SyntaxMode, TokenStreams, encode_semantic_tokens,
    tokenize_semantic, tokenize_with_syntax,
};
use lumink_language_toml::Toml;

#[test]
fn complete_textmate_stacks_for_each_input() {
    for group in ["", "syntax"] {
        for input in
            lumink_test_support::fixtures::inputs(env!("CARGO_MANIFEST_DIR"), group, &["toml"])
        {
            lumink_test_support::textmate::compare_input(&input, &mut Toml);
        }
    }
}

#[test]
fn empty_and_whitespace_sources_keep_the_explicit_root_and_exclude_line_terminators() {
    for source in ["", " \t", "\r\n \t\r\n\r\n"] {
        let document =
            tokenize_with_syntax(&mut Toml, source, Mode::Combined, SyntaxMode::Vscode).unwrap();
        let mut covered = vec![false; source.len()];
        for (range, scopes) in document.vscode_syntax().unwrap().runs() {
            assert_eq!(scopes, &["source.toml"][..]);
            covered[range.start as usize..range.end as usize].fill(true);
        }
        assert_eq!(
            covered,
            source
                .bytes()
                .map(|byte| !matches!(byte, b'\r' | b'\n'))
                .collect::<Vec<_>>()
        );
    }
}

fn check_semantics(path: &Path) {
    if path.is_dir() {
        for entry in fs::read_dir(path).unwrap() {
            check_semantics(&entry.unwrap().path());
        }
        return;
    }
    if path.extension().is_none_or(|extension| extension != "toml") {
        return;
    }
    let source = fs::read_to_string(path).unwrap();
    let zed = tokenize_with_syntax(&mut Toml, &source, Mode::Combined, SyntaxMode::Zed).unwrap();
    let vscode =
        tokenize_with_syntax(&mut Toml, &source, Mode::Combined, SyntaxMode::Vscode).unwrap();
    let semantic_only =
        tokenize_with_syntax(&mut Toml, &source, Mode::SemanticOnly, SyntaxMode::Vscode).unwrap();
    let independent = tokenize_semantic(&mut Toml, &source).unwrap();
    let TokenStreams::Vscode { semantic: raw, .. } = Toml
        .collect_vscode_tokens(&source, Mode::Combined)
        .unwrap()
        .unwrap()
    else {
        unreachable!()
    };
    assert_eq!(raw, zed.semantic_tokens(), "{}: raw stream", path.display());
    for document in [&vscode, &semantic_only, &independent] {
        assert_eq!(
            zed.semantic_tokens(),
            document.semantic_tokens(),
            "{}",
            path.display()
        );
        for encoding in [PositionEncoding::Utf8, PositionEncoding::Utf16] {
            assert_eq!(
                encode_semantic_tokens(&zed, encoding),
                encode_semantic_tokens(document, encoding),
                "{}: {encoding:?}",
                path.display()
            );
        }
    }
}

#[test]
fn every_fixture_preserves_tombi_roles_ranges_and_both_lsp_position_encodings() {
    check_semantics(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/inputs"));
}

#[test]
fn native_precision_keeps_valid_roles_beyond_the_reference_grammar() {
    let source = include_str!("../inputs/syntax/grammar-boundaries.toml");
    assert!(taplo::parser::parse(source).errors.is_empty());
    let document =
        tokenize_with_syntax(&mut Toml, source, Mode::Combined, SyntaxMode::Vscode).unwrap();
    let syntax = document.vscode_syntax().unwrap();
    let mut actual = vec![None; source.len()];
    for (range, scopes) in syntax.runs() {
        actual[range.start as usize..range.end as usize].fill(Some(scopes));
    }
    for (marker, text, scopes) in [
        (
            "\"\" =",
            "\"\"",
            &[
                "source.toml",
                "meta.entry.toml",
                "support.type.property-name.toml",
            ][..],
        ),
        (
            "'' =",
            "''",
            &[
                "source.toml",
                "meta.entry.toml",
                "support.type.property-name.toml",
            ][..],
        ),
        (
            "\"quoted\\\"key\" =",
            "\"quoted\\\"key\"",
            &[
                "source.toml",
                "meta.entry.toml",
                "support.type.property-name.toml",
            ][..],
        ),
        (
            "[1e0,",
            "1e0",
            &[
                "source.toml",
                "meta.array.toml",
                "constant.numeric.float.toml",
            ][..],
        ),
        (
            "1.0e+0",
            "1.0e+0",
            &[
                "source.toml",
                "meta.array.toml",
                "constant.numeric.float.toml",
            ][..],
        ),
        (
            "1e1_0_0",
            "1e1_0_0",
            &[
                "source.toml",
                "meta.array.toml",
                "constant.numeric.float.toml",
            ][..],
        ),
        (
            "offset-lower = 1979-05-27t07:32:00.5z",
            "1979-05-27t07:32:00.5z",
            &["source.toml", "constant.other.time.datetime.offset.toml"][..],
        ),
        (
            "[\"\"]",
            "\"\"",
            &[
                "source.toml",
                "meta.table.toml",
                "support.type.property-name.table.toml",
            ][..],
        ),
        (
            "[\"quoted\\\"table\"]",
            "\"quoted\\\"table\"",
            &[
                "source.toml",
                "meta.table.toml",
                "support.type.property-name.table.toml",
            ][..],
        ),
    ] {
        let start = source.find(marker).unwrap() + marker.find(text).unwrap();
        assert!(
            actual[start..start + text.len()]
                .iter()
                .all(|candidate| candidate.is_some_and(|stack| stack == scopes)),
            "{text}"
        );
    }
    let reference = lumink_test_support::textmate::parse(
        source,
        include_str!("../snapshots/textmate/syntax/grammar-boundaries.toml.tsv"),
    )
    .unwrap();
    let (mut total, mut exact, mut leaf) = (0, 0, 0);
    for run in &reference {
        let scopes = &run.scopes;
        for offset in run.range.clone() {
            total += 1;
            let candidate = actual[offset as usize].unwrap();
            exact += usize::from(candidate == scopes.as_slice());
            leaf += usize::from(candidate.leaf() == scopes.last().copied());
        }
    }
    assert_eq!(
        (reference.len(), syntax.runs().len(), total, exact, leaf),
        (82, 63, 341, 259, 259)
    );
}
