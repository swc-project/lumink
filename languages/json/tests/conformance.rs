use lumink_core::{
    Highlighter, Language, Mode, SyntaxMode, Theme, tokenize_semantic, tokenize_with_syntax,
};
use lumink_language_json::{Json, Jsonc};
use lumink_test_support::{fixtures, textmate};
use lumink_theme_compiler::ThemeSource;

#[test]
fn json_key_capture_is_needed_when_the_actual_semantic_stream_is_empty() {
    let source = "{\"key\":\"value\"}";
    let bytes = ThemeSource::from_json(
        br##"{
        "name":"distinct JSON roles",
        "document":{},
        "syntax":{"string":"#001100","property":"#110000","property.json_key":"#220000"}
    }"##,
    )
    .unwrap()
    .compile()
    .unwrap();
    let theme = Theme::from_bytes(&bytes).unwrap();
    let mut highlighter = Highlighter::with_mode(Json, &theme, Mode::Combined).unwrap();
    let document = highlighter.highlight_document(source).unwrap();
    assert!(document.tokens().semantic_tokens().is_empty());
    for (position, color) in [(2, [0x22, 0, 0, 255]), (8, [0, 0x11, 0, 255])] {
        let span = document
            .styled()
            .spans()
            .iter()
            .find(|span| span.range.contains(&position))
            .unwrap();
        assert_eq!(span.style.foreground, Some(color));
    }
}

#[test]
fn textmate_and_semantic_references() {
    fn check(
        mut language: impl Language<Error = lumink_core::InvalidOutput>,
        input: &fixtures::Input,
    ) {
        let record: serde_json::Value = serde_json::from_str(&input.read("tsgo", "json")).unwrap();
        assert_eq!(record["sourceHash"], fixtures::sha256(&input.source));
        assert!(record.get("result").unwrap().is_null());
        let semantic = tokenize_semantic(&mut language, &input.source).unwrap();
        assert!(semantic.semantic_tokens().is_empty());
        textmate::compare_input(input, &mut language);
    }
    for input in fixtures::inputs(env!("CARGO_MANIFEST_DIR"), "", &["json", "jsonc"]) {
        if input.name.ends_with(".jsonc") {
            check(Jsonc, &input);
        } else {
            check(Json, &input);
        }
    }
}

fn check_recovery(mut language: impl Language<Error = lumink_core::InvalidOutput>, source: &str) {
    for mode in [Mode::SyntaxOnly, Mode::Combined] {
        let zed = tokenize_with_syntax(&mut language, source, mode, SyntaxMode::Zed).unwrap();
        assert!(zed.semantic_tokens().is_empty());
        let vscode = tokenize_with_syntax(&mut language, source, mode, SyntaxMode::Vscode).unwrap();
        assert!(vscode.semantic_tokens().is_empty());
        textmate::validate_ranges(
            source,
            vscode
                .vscode_syntax()
                .unwrap()
                .runs()
                .map(|(range, _)| range),
        )
        .unwrap();
    }
}

#[test]
fn truncated_input() {
    let source = include_str!("inputs/sample.jsonc").replace('\n', "\r\n");
    for end in source.char_indices().map(|(n, _)| n).chain([source.len()]) {
        check_recovery(Json, &source[..end]);
        check_recovery(Jsonc, &source[..end]);
    }
}

#[test]
fn damaged_members() {
    let source = "{\"bad\": ,\"ok\":\"\\u0061\\😀\"}";
    check_recovery(Json, source);
    let zed = tokenize_with_syntax(&mut Json, source, Mode::Combined, SyntaxMode::Zed).unwrap();
    let captures = zed.captures().unwrap();
    let has = |name, text| {
        captures.iter().any(|capture| {
            let range = &capture.range;
            zed.metadata().capture_names[capture.kind.0 as usize] == name
                && &source[range.start as usize..range.end as usize] == text
        })
    };
    assert!(has("property.json_key", "\"ok\""));
    assert!(has("string.escape", "\\u0061"));

    let vscode =
        tokenize_with_syntax(&mut Json, source, Mode::Combined, SyntaxMode::Vscode).unwrap();
    let scopes = vscode.vscode_syntax().unwrap();
    assert!(scopes.runs().any(|(range, stack)| {
        stack.leaf() == Some("invalid.illegal.unrecognized-string-escape.json")
            && &source[range.start as usize..range.end as usize] == "\\😀"
    }));

    check_recovery(Jsonc, "[\"unfinished\r\n, /* pending");
    check_recovery(Jsonc, "{\"x\":1, // end\r\n}");
}

#[test]
fn dictionary_value_includes_its_comma_but_not_the_next_gap() {
    let source = "{\"a\": [1,2] /** t\r\n😀 */, \"b\":false}";
    let doc =
        tokenize_with_syntax(&mut Jsonc, source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap();
    let runs = doc.vscode_syntax().unwrap().runs();
    let mut tail = runs.skip_while(|(span, _)| !source[span.start as usize..].starts_with(']'));
    let value = "meta.structure.dictionary.value.json.comments";
    let comment = "comment.block.documentation.json.comments";
    for (text, in_value, in_comment) in [
        ("]", true, false),
        (" ", true, false),
        ("/**", true, true),
        (" t", true, true),
        ("😀 ", true, true),
        ("*/", true, true),
        (",", true, false),
        (" ", false, false),
        ("\"", false, false),
    ] {
        let (span, stack) = tail.next().unwrap();
        assert_eq!(&source[span.start as usize..span.end as usize], text);
        assert_eq!(stack.contains(value), in_value, "{text:?}");
        assert_eq!(stack.contains(comment), in_comment, "{text:?}");
    }
}

#[test]
fn invalid_words_stay_in_the_surrounding_run() {
    let source = "\u{feff} \tbad more\r\n[  err  ,\"\\x\\n\"]  ";
    let doc =
        tokenize_with_syntax(&mut Json, source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap();
    let text: Vec<_> = doc
        .vscode_syntax()
        .unwrap()
        .runs()
        .map(|(span, _)| &source[span.start as usize..span.end as usize])
        .collect();
    assert_eq!(
        text,
        [
            "\u{feff} \tbad more",
            "[",
            "  err  ",
            ",",
            "\"",
            "\\x",
            "\\n",
            "\"",
            "]",
            "  "
        ]
    );
}
