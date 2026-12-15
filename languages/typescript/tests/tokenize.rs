use lumink_core::{
    ByteRange, InvalidOutput, Language, Mode, PositionEncoding, SyntaxMode, TokenizeError,
    encode_semantic_tokens, tokenize, tokenize_semantic, tokenize_with_syntax,
};
use lumink_language_typescript::TypeScript;

#[test]
fn destructuring_keys_require_a_resolved_source_member() {
    let cases = [
        (
            "declare const input: any; const { field: alias } = input;",
            None,
        ),
        ("const { field: alias } = missing;", None),
        (
            "declare const input: {}; const { field: alias } = input;",
            None,
        ),
        ("function f({ field: alias }: any) {}", None),
        (
            "declare const input: any; let alias; ({ field: alias } = input);",
            None,
        ),
        (
            "declare const input: { field: number }; const { field: alias } = input;",
            Some(("property", 0)),
        ),
        (
            "declare const input: { readonly field: number }; const { field: alias } = input;",
            Some(("property", 2)),
        ),
        (
            "function f({ field: alias }: { readonly field: number }) {}",
            Some(("property", 2)),
        ),
        (
            "declare function input(): { field: number }; const { field: alias } = input();",
            Some(("property", 0)),
        ),
        (
            "interface Base { field: number } interface Child extends Base {} declare const input: Child; const { field: alias } = input;",
            Some(("property", 0)),
        ),
        (
            "interface Box<T> { field: T } declare const input: Box<number>; const { field: alias } = input;",
            Some(("property", 0)),
        ),
        (
            "declare const input: { field: number } | {}; const { field: alias } = input;",
            None,
        ),
        (
            "declare const input: { readonly field: number }; let alias; ({ field: alias } = input);",
            Some(("property", 1)),
        ),
    ];
    for (source, expected) in cases {
        // The parameter's annotation follows its pattern; all other cases put
        // the reference key after the member declaration.
        let start = source.find("{ field: alias }").unwrap() + 2;
        let range = ByteRange {
            start: u32::try_from(start).unwrap(),
            end: u32::try_from(start + 5).unwrap(),
        };
        let doc = tokenize(&mut TypeScript::default(), source, Mode::Combined).unwrap();
        let actual = doc
            .semantic_tokens()
            .iter()
            .find(|token| token.range == range)
            .map(|token| {
                (
                    doc.metadata().legend.token_types[token.kind.0 as usize],
                    token.modifiers,
                )
            });
        assert_eq!(actual, expected, "{source}");
    }
}

#[test]
fn nested_destructuring_reuses_member_and_tuple_queries() {
    let source = r#"
declare const input: [{ nested: { readonly leaf: number } }];
const [{ nested: { leaf: first = 0 } }] = input;
const [{ "nested": { leaf: second } }] = input;
const [{ ["nested"]: { leaf: third } }] = input;
declare const unknown: [{ nested: any }];
const [{ nested: { leaf: fourth } }] = unknown;
"#;
    let doc = tokenize(&mut TypeScript::default(), source, Mode::Combined).unwrap();
    for (text, expected) in [
        ("leaf: first", Some(2)),
        ("leaf: second", Some(2)),
        ("leaf: third", Some(2)),
        ("leaf: fourth", None),
    ] {
        let start = u32::try_from(source.find(text).unwrap()).unwrap();
        let token = doc
            .semantic_tokens()
            .iter()
            .find(|token| token.range == (start..start + 4).into());
        assert_eq!(token.map(|token| token.modifiers), expected, "{text}");
        if let Some(token) = token {
            assert_eq!(
                doc.metadata().legend.token_types[token.kind.0 as usize],
                "property"
            );
        }
    }
}

#[test]
fn labels_do_not_emit_semantic_tokens() {
    let source = "outer: for (;;) { if (stop) break outer; continue outer; }";
    let doc = tokenize(&mut TypeScript::default(), source, Mode::Combined).unwrap();
    assert!(doc.semantic_tokens().is_empty());
    let labels: Vec<_> = doc
        .captures()
        .unwrap()
        .iter()
        .filter(|capture| doc.metadata().capture_names[capture.kind.0 as usize] == "label")
        .map(|capture| &source[capture.range.start as usize..capture.range.end as usize])
        .collect();
    assert_eq!(labels, ["outer", "outer", "outer"]);
}

#[test]
fn wide_destructuring_does_not_share_a_sibling_query_budget() {
    use std::fmt::Write;
    let mut source = String::from("declare const input: {");
    for index in 0..3_000 {
        write!(source, "field{index}: number;").unwrap();
    }
    source.push_str("}; const {");
    let start = u32::try_from(source.len()).unwrap();
    for index in 0..3_000 {
        write!(source, "field{index}: value{index},").unwrap();
    }
    source.push_str("} = input;");
    let doc = tokenize(&mut TypeScript::default(), &source, Mode::Combined).unwrap();
    let keys = doc
        .semantic_tokens()
        .iter()
        .filter(|token| {
            token.range.start >= start
                && doc.metadata().legend.token_types[token.kind.0 as usize] == "property"
        })
        .count();
    assert_eq!(keys, 3_000);
}

#[test]
fn returns_lexical_and_semantic_tokens_in_original_coordinates() {
    let source = "function f(value: number) { return value; }";
    let input = tokenize(&mut TypeScript::default(), source, Mode::Combined).unwrap();
    let names = input.metadata().capture_names;
    let legend = &input.metadata().legend;
    let parameters: Vec<_> = input
        .semantic_tokens()
        .iter()
        .filter(|token| legend.token_types[token.kind.0 as usize] == "parameter")
        .map(|token| (token.range, token.modifiers))
        .collect();
    assert_eq!(
        parameters,
        [(ByteRange::from(11..16), 1), (ByteRange::from(35..40), 0)]
    );
    assert!(input.captures().unwrap().iter().any(|capture| {
        capture.range == (18..24).into() && names[capture.kind.0 as usize] == "type.builtin"
    }));
}

#[test]
fn rejects_semantic_only_mode() {
    assert!(matches!(
        tokenize(&mut TypeScript::default(), "", Mode::SemanticOnly),
        Err(TokenizeError::Invalid(InvalidOutput::UnsupportedMode(
            Mode::SemanticOnly
        )))
    ));
}

#[test]
fn semantic_export_preserves_both_syntax_projections_without_enabling_semantic_only_coloring() {
    let source = concat!(
        "export const 名称 = factory();\r\n",
        "function factory() { return (值: string) => 值; }\r\n",
        "名称(\"😀\"); undefined; undef\\u0069ned;\r\n",
        "function shadow(undefined: number) { return undefined; }\r\n",
        "type U = undefined; const flags = /x+/giu;\r\n",
    );
    for mut language in [TypeScript::default(), TypeScript::without_builtins()] {
        assert_eq!(
            language.metadata().modes,
            [Mode::SyntaxOnly, Mode::Combined]
        );
        let semantic = tokenize_semantic(&mut language, source).unwrap();
        assert!(semantic.captures().is_none());
        assert!(semantic.vscode_syntax().is_none());
        assert!(semantic.syntax_mode().is_none());
        assert!(!semantic.semantic_tokens().is_empty());
        for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
            let combined =
                tokenize_with_syntax(&mut language, source, Mode::Combined, syntax).unwrap();
            assert_eq!(semantic.semantic_tokens(), combined.semantic_tokens());
            for encoding in [
                PositionEncoding::Utf8,
                PositionEncoding::Utf16,
                PositionEncoding::Utf32,
            ] {
                assert_eq!(
                    encode_semantic_tokens(&semantic, encoding).unwrap(),
                    encode_semantic_tokens(&combined, encoding).unwrap(),
                );
            }
        }
    }
}

#[test]
fn uncertain_import_alias_references_have_no_semantic_classification() {
    let source = "import * as External from './dep'; import A = External.Item; type Result = A;";
    let reference = u32::try_from(source.rfind("A;").unwrap()).unwrap();
    let range = reference..reference + 1;
    let input = tokenize(&mut TypeScript::default(), source, Mode::Combined).unwrap();
    assert!(
        input
            .semantic_tokens()
            .iter()
            .all(|token| token.range.end <= range.start || range.end <= token.range.start)
    );
}

#[test]
fn unresolved_imports_leave_call_styling_to_captures() {
    let source = r"
import { type T as Inline, run as external } from 'pkg';
import type { V as Whole } from 'pkg';
external;
external();
declare const known: { invalid: number };
known.invalid();
";
    let doc = tokenize(&mut TypeScript::default(), source, Mode::Combined).unwrap();
    let metadata = doc.metadata();
    let semantic: Vec<_> = doc
        .semantic_tokens()
        .iter()
        .map(|token| {
            let text = &source[token.range.start as usize..token.range.end as usize];
            (text, metadata.legend.token_types[token.kind.0 as usize])
        })
        .collect();
    assert!(
        semantic
            .iter()
            .all(|(name, _)| { !matches!(*name, "Inline" | "Whole" | "external") })
    );
    assert_eq!(
        semantic
            .iter()
            .filter(|token| **token == ("invalid", "property"))
            .count(),
        2
    );
    let calls: Vec<_> = doc
        .captures()
        .unwrap()
        .iter()
        .filter_map(|capture| {
            let kind = metadata.capture_names[capture.kind.0 as usize];
            matches!(kind, "function" | "function.method").then(|| {
                (
                    &source[capture.range.start as usize..capture.range.end as usize],
                    kind,
                )
            })
        })
        .collect();
    assert_eq!(
        calls,
        [("external", "function"), ("invalid", "function.method")]
    );
}

#[test]
fn builtin_undefined_uses_the_value_binding_and_not_the_token_spelling() {
    let source = r"
undefined;
function shadow(undefined: number) { return undefined; }
type U = undefined;
const object = { undefined: 1 };
object.undefined;
undef\u0069ned;
";
    let doc = tokenize(&mut TypeScript::default(), source, Mode::Combined).unwrap();
    let builtin_ranges: Vec<_> = doc
        .captures()
        .unwrap()
        .iter()
        .filter(|capture| {
            doc.metadata().capture_names[capture.kind.0 as usize] == "constant.builtin"
        })
        .map(|capture| capture.range)
        .collect();
    let escaped = r"undef\u0069ned";
    let start = u32::try_from(source.find(escaped).unwrap()).unwrap();
    assert_eq!(
        builtin_ranges,
        [
            ByteRange::from(1..10),
            ByteRange::from(start..start + escaped.len() as u32)
        ]
    );
    assert!(
        doc.semantic_tokens()
            .iter()
            .all(|token| !builtin_ranges.contains(&token.range))
    );
    let local = u32::try_from(source.find("undefined; }").unwrap()).unwrap();
    assert!(doc.semantic_tokens().iter().any(|token| {
        token.range == (local..local + 9).into()
            && doc.metadata().legend.token_types[token.kind.0 as usize] == "parameter"
    }));
}

#[test]
fn string_escape_captures_partition_string_and_template_segments() {
    let source = concat!(
        r#"const string = "a\n\x41\u0042\u{03b1}\\\q";"#,
        r#"const template = `\${name}${string}\``;"#,
        "const continued = \"a\\\r\nb\";",
    );
    let doc = tokenize(&mut TypeScript::default(), source, Mode::Combined).unwrap();
    let names = doc.metadata().capture_names;
    let captures = doc.captures().unwrap();
    assert!(
        captures
            .windows(2)
            .all(|pair| pair[0].range.end <= pair[1].range.start)
    );
    let escapes: Vec<_> = captures
        .iter()
        .filter(|capture| names[capture.kind.0 as usize] == "string.escape")
        .map(|capture| &source[capture.range.start as usize..capture.range.end as usize])
        .collect();
    assert_eq!(
        escapes,
        [
            r"\n",
            r"\x41",
            r"\u0042",
            r"\u{03b1}",
            r"\\",
            r"\q",
            r"\$",
            r"\`",
            "\\\r\n"
        ]
    );
}
