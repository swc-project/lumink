use lumink_core::{Language, Mode, Selector, Style, Theme, compose, tokenize, tokenize_semantic};
use lumink_language_python::{Python, PythonError};

use lumink_test_support::palette;

#[test]
fn collection_is_reusable_and_source_local() {
    let mut language = Python;
    let declared = tokenize(
        &mut language,
        "def local(): pass\nlocal()\n",
        Mode::Combined,
    )
    .unwrap();
    assert_eq!(declared.semantic_tokens().len(), 2);
    let next = tokenize(&mut language, "local()\n", Mode::Combined).unwrap();
    assert!(next.semantic_tokens().is_empty());
    assert!(next.captures().unwrap().iter().any(|capture| {
        next.metadata().capture_names[capture.kind.0 as usize] == "function.call"
    }));
}

#[test]
fn nested_match_captures_bind_before_the_guard_and_body() {
    let source = r#"match value:
    case Point(x, data={"key": y, **rest}) if x:
        result = y, rest
"#;
    let document = tokenize(&mut Python, source, Mode::Combined).unwrap();
    let variables = document
        .semantic_tokens()
        .iter()
        .filter(|token| document.metadata().legend.token_types[token.kind.0 as usize] == "variable")
        .map(|token| &source[token.range.start as usize..token.range.end as usize])
        .collect::<Vec<_>>();
    assert_eq!(variables, ["x", "y", "rest", "x", "result", "y", "rest"]);
}

#[test]
fn empty_modules_and_unsupported_modes_obey_metadata() {
    let document = tokenize(&mut Python, "", Mode::Combined).unwrap();
    assert!(document.semantic_tokens().is_empty());
    assert!(document.captures().unwrap().is_empty());
    assert_eq!(
        document.metadata().modes,
        [Mode::SyntaxOnly, Mode::Combined]
    );
    assert!(matches!(
        Python.collect_tokens("", Mode::SemanticOnly),
        Err(PythonError::UnsupportedMode)
    ));
}

#[test]
fn independent_semantics_preserve_combined_metadata_and_source_isolation() {
    let mut language = Python;
    let document = tokenize_semantic(&mut language, "def local(): pass\nlocal()\n").unwrap();
    assert_eq!(document.mode(), Mode::SemanticOnly);
    assert_eq!(
        document.metadata().modes,
        [Mode::SyntaxOnly, Mode::Combined]
    );
    assert!(document.captures().is_none());
    assert!(document.vscode_syntax().is_none());
    assert_eq!(document.semantic_tokens().len(), 2);
    assert!(
        tokenize_semantic(&mut language, "local()\n")
            .unwrap()
            .semantic_tokens()
            .is_empty()
    );
    assert!(
        tokenize_semantic(&mut language, "")
            .unwrap()
            .semantic_tokens()
            .is_empty()
    );
}

#[test]
fn original_utf8_and_crlf_ranges_survive_recovery() {
    let source = "# 😀\r\ndef café(名字: str = 'λ'):\r\n    return f'{名字!r}'\r\n";
    for end in source
        .char_indices()
        .map(|(offset, _)| offset)
        .chain([source.len()])
    {
        let document = tokenize(&mut Python, &source[..end], Mode::Combined).unwrap();
        let semantic = tokenize_semantic(&mut Python, &source[..end]).unwrap();
        assert_eq!(document.semantic_tokens(), semantic.semantic_tokens());
        for token in document.semantic_tokens() {
            assert!(
                source
                    .get(token.range.start as usize..token.range.end as usize)
                    .is_some()
            );
        }
        let spans = compose(&document, &Theme::default()).unwrap();
        assert_eq!(spans.last().map_or(0, |span| span.range.end), end);
    }
}

#[test]
fn builtin_semantics_and_explicit_fields_compose_over_call_syntax() {
    let source = "from builtins import len as local_len\nlen([])\nlocal_len([])\n";
    let document = tokenize(&mut Python, source, Mode::Combined).unwrap();
    let theme = Theme {
        document_style: palette::style("base").into(),
        styles: [
            ("function", palette::style("function").into()),
            (
                "function.builtin",
                palette::style("function.builtin").into(),
            ),
        ]
        .into_iter()
        .collect(),
        semantic_rules: vec![(
            Selector::parse("function.defaultLibrary:python").unwrap(),
            Style {
                underline: Some(true),
                ..Style::default()
            }
            .into(),
        )],
        ..Theme::default()
    };
    let mut bytes = vec![theme.base_style(); source.len()];
    for span in compose(&document, &theme).unwrap() {
        bytes[span.range].fill(span.style);
    }
    let builtin = source.find("\nlen").unwrap() + 1;
    let alias = source.rfind("local_len").unwrap();
    assert_eq!(
        bytes[builtin],
        Style {
            underline: Some(true),
            ..palette::style("function.builtin")
        }
    );
    assert_eq!(bytes[alias], palette::style("function"));
}

#[test]
fn recursive_member_evidence_keeps_unknown_without_a_depth_cutoff() {
    let source = "class Link:\n    def __init__(self):\n        self.next = self.next\n    def finish(self):\n        pass\nroot = Link()\nroot.next.next.finish()\n";
    let document = tokenize(&mut Python, source, Mode::Combined).unwrap();
    let start = source.rfind("finish").unwrap() as u32;
    let token = document
        .semantic_tokens()
        .iter()
        .find(|token| token.range.start == start)
        .unwrap();
    assert_eq!(
        document.metadata().legend.token_types[token.kind.0 as usize],
        "property"
    );
}
