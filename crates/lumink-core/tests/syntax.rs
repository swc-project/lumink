mod support;

use std::convert::Infallible;

use lumink_core::{
    ByteRange, InvalidOutput, Language, LanguageMetadata, Mode, SyntaxMode, TokenStreams,
    TokenizeError, VscodeSyntax, VscodeSyntaxBuilder, tokenize_with_syntax,
};
use support::{Fixture, token};

fn assert_runs(syntax: &VscodeSyntax, expected: &[(ByteRange, &[&str])]) {
    assert_eq!(syntax.runs().len(), expected.len());
    for ((range, stack), (expected_range, names)) in syntax.runs().zip(expected) {
        assert_eq!(range, *expected_range);
        assert_eq!(stack, *names);
    }
}

struct Both(Option<TokenStreams>);

impl Language for Both {
    type Error = Infallible;
    fn metadata(&self) -> &'static LanguageMetadata {
        Fixture(None).metadata()
    }
    fn collect_tokens(&mut self, _: &str, _: Mode) -> Result<TokenStreams, Self::Error> {
        panic!("the selected syntax must be collected directly")
    }
    fn collect_vscode_tokens(
        &mut self,
        _: &str,
        _mode: Mode,
    ) -> Option<Result<TokenStreams, Self::Error>> {
        self.0.take().map(Ok)
    }
}

#[test]
fn exact_runs_preserve_gaps_and_the_complete_stack() {
    let mut builder = VscodeSyntaxBuilder::new();
    let parent = ["source.test", "meta.group.test", "variable.other.test"];
    builder.push_run((0..1).into(), &parent);
    builder.push_run((2..3).into(), &parent);
    let syntax = builder.finish("a b").unwrap();
    let mut lang = Both(Some(TokenStreams::Vscode {
        syntax,
        semantic: vec![token(2, 3, 0, 1)],
    }));
    let doc = tokenize_with_syntax(&mut lang, "a b", Mode::Combined, SyntaxMode::Vscode).unwrap();
    assert_eq!(doc.syntax_mode(), Some(SyntaxMode::Vscode));
    assert!(doc.captures().is_none());
    assert_runs(
        doc.vscode_syntax().unwrap(),
        &[((0..1).into(), &parent), ((2..3).into(), &parent)],
    );
    assert_eq!(doc.semantic_tokens(), &[token(2, 3, 0, 1)]);
}

#[cfg(debug_assertions)]
#[test]
fn rejects_invalid_stacks_ranges_and_overlap() {
    for (spans, expected) in [
        (vec![((0..3).into(), vec![])], InvalidOutput::VscodeRun(0)),
        (
            vec![((1..3).into(), vec!["source"])],
            InvalidOutput::VscodeRun(0),
        ),
        (
            vec![
                ((0..3).into(), vec!["source"]),
                ((0..3).into(), vec!["nested"]),
            ],
            InvalidOutput::VscodeOverlap(1),
        ),
    ] {
        let mut builder = VscodeSyntaxBuilder::new();
        for (range, stack) in spans {
            builder.push_run(range, &stack);
        }
        assert_eq!(builder.finish("中").unwrap_err(), expected);
    }

    let mut builder = VscodeSyntaxBuilder::new();
    builder.push_run((1..3).into(), &["source"]);
    let mut lang = Both(Some(TokenStreams::Vscode {
        syntax: builder.finish("abc").unwrap(),
        semantic: vec![],
    }));
    assert!(matches!(
        tokenize_with_syntax(&mut lang, "中", Mode::Combined, SyntaxMode::Vscode),
        Err(TokenizeError::Invalid(InvalidOutput::VscodeRun(0)))
    ));
}

#[test]
fn vocabulary_checks_follow_debug_assertions() {
    let mut lang = Both(Some(TokenStreams::Zed {
        captures: vec![support::capture(0, 1, 0)],
        semantic: vec![],
    }));
    let result = tokenize_with_syntax(&mut lang, "a", Mode::Combined, SyntaxMode::Vscode);
    if cfg!(debug_assertions) {
        assert!(matches!(
            result,
            Err(TokenizeError::Invalid(InvalidOutput::WrongSyntax { .. }))
        ));
    } else {
        assert_eq!(result.unwrap().syntax_mode(), Some(SyntaxMode::Zed));
    }
}

#[cfg(not(debug_assertions))]
#[test]
fn exact_runs_pass_through_without_boundary_checks() {
    let mut builder = VscodeSyntaxBuilder::new();
    let range = ByteRange::from(1..3);
    builder.push_run(range, &["source"]);
    let mut lang = Both(Some(TokenStreams::Vscode {
        syntax: builder.finish("中").unwrap(),
        semantic: vec![],
    }));
    let doc = tokenize_with_syntax(&mut lang, "中", Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap();
    assert_runs(doc.vscode_syntax().unwrap(), &[(range, &["source"])]);
}

#[test]
fn semantic_only_skips_syntax_even_for_an_unimplemented_vocabulary() {
    let mut lang = Fixture(Some(TokenStreams::SemanticOnly { semantic: vec![] }));
    assert!(matches!(
        tokenize_with_syntax(&mut lang, "", Mode::Combined, SyntaxMode::Vscode),
        Err(TokenizeError::Invalid(InvalidOutput::UnsupportedSyntax(
            SyntaxMode::Vscode
        )))
    ));
    let doc = tokenize_with_syntax(&mut lang, "", Mode::SemanticOnly, SyntaxMode::Vscode).unwrap();
    assert_eq!(doc.syntax_mode(), None);
}

#[test]
fn parser_layers_preserve_context_whitespace_and_unicode_line_coordinates() {
    let source = "名 = 1\r\nx\n";
    let mut builder = VscodeSyntaxBuilder::new();
    builder.push_layer((0..source.len() as u32).into(), &["source.test"]);
    builder.push_layer((0..7).into(), &["meta.declaration.test"]);
    builder.push_layer((0..3).into(), &["entity.name.test"]);
    builder.push_layer((6..7).into(), &["constant.numeric.test"]);
    let syntax = builder.finish(source).unwrap();
    assert_runs(
        &syntax,
        &[
            (
                (0..3).into(),
                &["source.test", "meta.declaration.test", "entity.name.test"][..],
            ),
            ((3..6).into(), &["source.test", "meta.declaration.test"][..]),
            (
                (6..7).into(),
                &[
                    "source.test",
                    "meta.declaration.test",
                    "constant.numeric.test",
                ][..],
            ),
            ((9..10).into(), &["source.test"][..]),
        ],
    );
}

#[test]
fn coextensive_parser_layers_keep_registration_order() {
    let mut builder = VscodeSyntaxBuilder::new();
    builder.push_layer((0..2).into(), &["source.test"]);
    for _ in 0..2000 {
        builder.push_layer((0..1).into(), &["meta.group.test"]);
    }
    builder.push_layer((1..2).into(), &["variable.test"]);
    let syntax = builder.finish("ab").unwrap();
    let runs = syntax.runs().collect::<Vec<_>>();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].1.len(), 2001);
    assert_eq!(runs[0].1.iter_rev().last(), Some("source.test"));
    assert_eq!(runs[1].0, (1..2).into());
    assert_eq!(runs[1].1, &["source.test", "variable.test"][..]);
}

#[cfg(debug_assertions)]
#[test]
fn parser_layers_reject_invalid_ranges_before_assembling_runs() {
    for range in [
        (1..2).into(),
        (0..4).into(),
        (4..5).into(),
        ByteRange { start: 2, end: 1 },
    ] {
        let mut builder = VscodeSyntaxBuilder::new();
        builder.push_layer((0..3).into(), &["source.test"]);
        builder.push_layer(range, &["invalid.test"]);
        assert!(matches!(
            builder.finish("中"),
            Err(InvalidOutput::VscodeLayer(1))
        ));
    }
    let mut empty = VscodeSyntaxBuilder::new();
    empty.push_layer((2..3).into(), &["outside.test"]);
    assert!(matches!(
        empty.finish(""),
        Err(InvalidOutput::VscodeLayer(0))
    ));
}

#[test]
fn parser_boundary_events_settle_on_crlf_and_eof() {
    let mut builder = VscodeSyntaxBuilder::new();
    builder.push_layer((0..5).into(), &["source.test"]);
    builder.push_layer((0..1).into(), &["old.test"]);
    builder.push_layer((1..2).into(), &["newline.test"]);
    builder.push_layer((2..5).into(), &["new.test"]);
    builder.push_layer((3..3).into(), &["empty.test"]);
    let syntax = builder.finish("a\r\nβ").unwrap();
    assert_runs(
        &syntax,
        &[
            ((0..1).into(), &["source.test", "old.test"][..]),
            ((3..5).into(), &["source.test", "new.test"][..]),
        ],
    );

    let mut empty = VscodeSyntaxBuilder::new();
    empty.push_layer((0..0).into(), &["empty.test"]);
    assert_eq!(empty.finish("").unwrap().runs().len(), 0);
}

#[test]
fn collected_layers_keep_registration_order_and_accept_more_input() {
    let layers = vec![
        ((0..5).into(), &["root"][..]),
        ((3..3).into(), &["empty"][..]),
        ((1..4).into(), &[][..]),
        ((3..5).into(), &["parent"][..]),
    ];
    let mut builder = layers.into_iter().collect::<VscodeSyntaxBuilder>();
    builder.push_layer((3..5).into(), &["child"]);
    builder.push_layer((0..1).into(), &["first"]);
    builder.push_run((3..4).into(), &["exact"]);
    assert_runs(
        &builder.finish("a\r\nbc").unwrap(),
        &[
            ((0..1).into(), &["root", "first"][..]),
            ((3..4).into(), &["exact"][..]),
            ((4..5).into(), &["root", "parent", "child"][..]),
        ],
    );
}

#[cfg(debug_assertions)]
#[test]
fn collected_layers_report_invalid_ranges_after_filtering() {
    let builder = [
        ((0..0).into(), &["empty"][..]),
        ((0..2).into(), &["valid"][..]),
        ((0..1).into(), &[][..]),
        ((1..2).into(), &["inside a character"][..]),
    ]
    .into_iter()
    .collect::<VscodeSyntaxBuilder>();
    assert!(matches!(
        builder.finish("é"),
        Err(InvalidOutput::VscodeLayer(1))
    ));
}

#[test]
fn convenience_composition_checks_the_syntax_vocabulary() {
    let mut builder = VscodeSyntaxBuilder::new();
    builder.push_run((0..1).into(), &["source.test"]);
    let syntax = builder.finish("x").unwrap();
    let mut language = Both(Some(TokenStreams::Vscode {
        syntax,
        semantic: vec![],
    }));
    let document =
        tokenize_with_syntax(&mut language, "x", Mode::Combined, SyntaxMode::Vscode).unwrap();
    assert!(lumink_core::compose(&document, &lumink_core::Theme::default()).is_err());
}
