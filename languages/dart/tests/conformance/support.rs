use lumink_core::{Language, Mode, SyntaxMode, TokenStreams, tokenize_with_syntax};
use lumink_language_dart::{Dart, parser::span_text};

pub(super) fn check_projections(source: &str) {
    let collect = |mode, syntax| tokenize_with_syntax(&mut Dart, source, mode, syntax).unwrap();
    let semantic = collect(Mode::SemanticOnly, SyntaxMode::Zed);
    assert_eq!(semantic.syntax_mode(), None);
    let tokens = semantic.semantic_tokens();
    assert!(
        tokens
            .windows(2)
            .all(|w| w[0].range.end <= w[1].range.start)
    );
    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        let plain = collect(Mode::SyntaxOnly, syntax);
        let combined = collect(Mode::Combined, syntax);
        assert!(plain.semantic_tokens().is_empty());
        assert_eq!(combined.semantic_tokens(), tokens);
        assert_eq!(combined.captures(), plain.captures());
        if let Some(captures) = combined.captures() {
            assert!(
                captures
                    .windows(2)
                    .all(|w| w[0].range.end <= w[1].range.start)
            );
        }
        if let Some(stacks) = combined.vscode_syntax() {
            let mut end = 0;
            assert!(stacks.runs().eq(plain.vscode_syntax().unwrap().runs()));
            for (range, stack) in stacks.runs() {
                assert!(range.start >= end);
                assert!(stack.contains("source.dart"));
                end = range.end;
            }
        }
    }
    let vscode = Dart
        .collect_vscode_tokens(source, Mode::SemanticOnly)
        .unwrap()
        .unwrap();
    assert!(matches!(vscode, TokenStreams::SemanticOnly { .. }));
    assert_eq!(vscode.into_semantic_tokens(), tokens);
}

pub(super) fn bindings<'a>(source: &'a str, name: &str) -> Vec<(&'a str, u32)> {
    let legend = &Dart.metadata().legend;
    Dart.collect_semantic_tokens(source)
        .unwrap()
        .into_iter()
        .filter(|t| span_text(source, t.range) == name)
        .map(|t| (legend.token_types[t.kind.0 as usize], t.modifiers))
        .collect()
}
