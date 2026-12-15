use std::{convert::Infallible, sync::OnceLock};

use lumink_core::{
    ByteRange, Language, LanguageMetadata, Legend, Mode, Selector, SemanticToken, Style,
    StyledSpan, Theme, TokenStreams, TokenizedDocument, compose, tokenize,
};
use lumink_language_typescript::TypeScript;

use lumink_test_support::palette;
use palette::style;

struct SemanticOnly<'a> {
    semantic: &'a [SemanticToken],
}

impl Language for SemanticOnly<'_> {
    type Error = Infallible;

    fn metadata(&self) -> &'static LanguageMetadata {
        static METADATA: OnceLock<LanguageMetadata> = OnceLock::new();
        METADATA.get_or_init(|| {
            let typescript = TypeScript::default().metadata();
            LanguageMetadata {
                language: typescript.language,
                capture_names: &[],
                legend: Legend {
                    token_types: typescript.legend.token_types,
                    token_modifiers: typescript.legend.token_modifiers,
                },
                modes: typescript.modes,
                semantic_fallbacks: typescript.semantic_fallbacks,
            }
        })
    }

    fn collect_tokens(&mut self, _: &str, _: Mode) -> Result<TokenStreams, Self::Error> {
        Ok(TokenStreams::Zed {
            captures: Vec::new(),
            semantic: self.semantic.to_vec(),
        })
    }
}

fn byte_styles(spans: Vec<StyledSpan>) -> Vec<Style> {
    spans
        .into_iter()
        .flat_map(|span| std::iter::repeat_n(span.style, span.range.len()))
        .collect()
}

fn without_captures<'source>(input: &TokenizedDocument<'source>) -> TokenizedDocument<'source> {
    let mut language = SemanticOnly {
        semantic: input.semantic_tokens(),
    };
    tokenize(&mut language, input.source(), Mode::Combined).unwrap()
}

#[test]
fn production_captures_fill_the_lexical_gaps() {
    let source = include_str!("../inputs/witnesses/capture-witness.ts").replace("\r\n", "\n");
    let input = tokenize(&mut TypeScript::default(), &source, Mode::Combined).unwrap();
    assert_eq!(input.semantic_tokens().len(), 3);

    let theme = Theme {
        document_style: style("base").into(),
        styles: [
            ("function", style("function").into()),
            ("variable.parameter", style("variable.parameter").into()),
            ("type.builtin", style("type.builtin").into()),
            ("comment", style("comment").into()),
            ("keyword.control", style("keyword.control").into()),
            ("number", style("number").into()),
            ("variable", style("variable").into()),
        ]
        .into_iter()
        .collect(),
        semantic_rules: vec![(
            Selector::parse("parameter.declaration:typescript").unwrap(),
            Style {
                underline: Some(true),
                ..Style::default()
            }
            .into(),
        )],
        ..Theme::default()
    };
    let baseline = byte_styles(compose(&without_captures(&input), &theme).unwrap());
    let mut expected_baseline = vec![theme.base_style(); source.len()];
    expected_baseline[9..14].fill(style("function"));
    expected_baseline[15..20].fill(Style {
        underline: Some(true),
        ..style("variable.parameter")
    });
    expected_baseline[54..59].fill(style("variable.parameter"));
    assert_eq!(baseline, expected_baseline);

    // All other bytes, including both occurrences of the parameter, keep
    // exactly their previous style.
    let mut expected = baseline;
    for (name, range) in [
        ("type.builtin", 22..28),
        ("comment", 34..44),
        ("keyword.control", 47..53),
        ("number", 62..63),
    ] {
        expected[range].fill(style(name));
    }
    assert_eq!(byte_styles(compose(&input, &theme).unwrap()), expected);
}

#[test]
fn lexical_roles_style_only_the_witnessed_bytes() {
    let source = include_str!("../inputs/witnesses/lexical-witness.ts").replace("\r\n", "\n");
    let input = tokenize(&mut TypeScript::default(), &source, Mode::Combined).unwrap();
    let metadata = input.metadata();
    let theme = Theme {
        document_style: style("base").into(),
        styles: palette::SYNTAX_KEYS
            .iter()
            .map(|&name| (name, style(name).into()))
            .collect(),
        ..Theme::default()
    };
    let baseline = byte_styles(compose(&without_captures(&input), &theme).unwrap());
    let rendered = byte_styles(compose(&input, &theme).unwrap());
    let captures = input.captures().unwrap();

    for (range, text, name) in [
        (0..19, "#!/usr/bin/env node", "comment"),
        (20..26, "import", "keyword.import"),
        (27..31, "type", "keyword.declaration"),
        (41..45, "from", "keyword.import"),
        (63..71, "function", "keyword.declaration"),
        (83..84, ":", "punctuation.special"),
        (85..91, "number", "type.builtin"),
        (101..107, "\"if 7\"", "string"),
        (113..127, "/* return 7 */", "comment"),
        (130..132, "if", "keyword.control"),
        (134..138, "true", "boolean"),
        (139..141, "&&", "operator"),
        (151..155, "0x10", "number"),
        (170..178, "`number ", "string"),
        (178..180, "${", "punctuation.special"),
        (186..187, "}", "punctuation.special"),
        (188..190, "${", "punctuation.special"),
        (195..196, "}", "punctuation.special"),
        (196..197, "`", "string"),
        (212..216, "null", "constant.builtin"),
        (244..249, "false", "boolean"),
        (259..265, "1_000n", "number"),
        (298..300, "?.", "punctuation.delimiter"),
        (320..327, "extends", "keyword"),
        (353..358, "super", "variable.special"),
        (368..372, "this", "variable.special"),
        (457..458, "<", "punctuation.bracket"),
        (461..462, "<", "punctuation.bracket"),
        (468..469, ">", "punctuation.bracket"),
        (469..470, ">", "punctuation.bracket"),
        (490..491, "<", "operator"),
        (511..512, "/", "operator"),
        (531..535, "0b10", "number"),
        (537..540, "0o7", "number"),
        (542..545, "1e3", "number"),
        (563..567, "true", "type.builtin"),
        (585..589, "void", "type.builtin"),
        (591..595, "void", "keyword"),
    ] {
        assert_eq!(&source[range.clone()], text);
        let start = u32::try_from(range.start).unwrap();
        let end = u32::try_from(range.end).unwrap();
        let matching: Vec<_> = captures
            .iter()
            .filter(|capture| capture.range.start < end && start < capture.range.end)
            .map(|capture| {
                (
                    capture.range,
                    metadata.capture_names[capture.kind.0 as usize],
                )
            })
            .collect();
        assert_eq!(
            matching,
            [(ByteRange { start, end }, name)],
            "{text:?} at {range:?}"
        );
        assert!(
            rendered[range]
                .iter()
                .all(|style| *style == palette::style(name))
        );
    }

    assert_eq!(&source[273..289], "/return[0-9]+/gi");
    assert!(
        rendered[273..287]
            .iter()
            .all(|style| *style == palette::style("string.regex"))
    );
    assert!(
        rendered[287..289]
            .iter()
            .all(|style| *style == palette::style("keyword.operator.regex"))
    );

    for (range, name) in [
        (77..83, "number"),
        (142..148, "number"),
        (180..186, "number"),
        (190..195, "label"),
        (236..242, "return"),
        (251..257, "number"),
        (267..271, "type"),
        (300..306, "return"),
        (609..618, "undefined"),
        (624..633, "undefined"),
    ] {
        assert_eq!(&source[range.clone()], name);
        assert_eq!(rendered[range.clone()], baseline[range.clone()]);
    }
}

#[test]
fn name_captures_fill_syntax_gaps_beneath_resolved_semantic_styles() {
    let source = r#"
import type { Item } from "./item";
import { Link } from "./opaque";
import * as External from "./opaque";
function Link(this: Link) {}
declare const known: { field: number; run(): void };
known.field;
known.run();
unknown.field;
unknown.return;
unknown[key];
type Remote = External.Missing.Item;
type Short = External.Item;
class Child extends Missing {}
new Missing();
new External.Nested();
interface Derived extends External.Parent {}
class Impl implements External.Parent {}
"#;
    let input = tokenize(&mut TypeScript::default(), source, Mode::Combined).unwrap();
    let theme = Theme {
        document_style: style("base").into(),
        styles: palette::SYNTAX_KEYS
            .iter()
            .map(|&name| (name, style(name).into()))
            .collect(),
        semantic_rules: vec![(
            Selector::parse("method:typescript").unwrap(),
            style("semantic.method").into(),
        )],
        ..Theme::default()
    };
    let baseline = byte_styles(compose(&without_captures(&input), &theme).unwrap());
    let rendered = byte_styles(compose(&input, &theme).unwrap());
    let range_of = |context: &str, name: &str| {
        let start = source.find(context).unwrap() + context.find(name).unwrap();
        start..start + name.len()
    };
    for (context, name, role) in [
        ("type { Item }", "Item", "type"),
        ("{ Link }", "Link", "variable"),
        ("as External", "External", "variable"),
        ("function Link", "Link", "function"),
        ("this: Link", "Link", "type"),
        ("unknown.field", "field", "property"),
        ("extends Missing", "Missing", "type.class"),
        ("new Missing", "Missing", "type.class"),
        ("new External.Nested", "Nested", "type.class"),
        ("extends External.Parent", "Parent", "type"),
        ("implements External.Parent", "Parent", "type"),
        ("unknown[key]", "key", "variable"),
        ("unknown.return", "return", "property"),
        ("External.Missing.Item", "External", "variable"),
        ("External.Item", "External", "type"),
    ] {
        let range = range_of(context, name);
        assert_eq!(baseline[range.clone()], vec![style("base"); range.len()]);
        assert_eq!(rendered[range.clone()], vec![style(role); range.len()]);
    }
    for (context, name, role) in [
        ("known.field", "field", "property"),
        ("known.run", "run", "semantic.method"),
    ] {
        let range = range_of(context, name);
        assert_eq!(baseline[range.clone()], vec![style(role); range.len()]);
        assert_eq!(rendered[range.clone()], baseline[range]);
    }
}

#[test]
fn punctuation_uses_its_ast_role_in_the_composed_output() {
    let cases: &[(&str, &[(&str, &str)])] = &[
        (
            "type T = | A | (B & C);",
            &[("|", "special"), ("|", "special"), ("&", "special")],
        ),
        (
            "const bits = a | b & c;",
            &[("|", "operator"), ("&", "operator")],
        ),
        (
            "const result = (a) /* ? : */ ? b ? c : d : e;",
            &[
                ("?", "operator"),
                ("?", "operator"),
                (":", "operator"),
                (":", "operator"),
            ],
        ),
        (
            "interface I { field?: string; [key]?(): void; }",
            &[
                ("?", "special"),
                (":", "special"),
                ("?", "special"),
                (":", "special"),
            ],
        ),
        (
            "declare function f(value?: I): void; value?.field;",
            &[
                ("?", "special"),
                (":", "special"),
                (":", "special"),
                ("?.", "delimiter"),
            ],
        ),
        (
            "type Map<T> = { [K in keyof T]: T[K] };",
            &[(":", "special")],
        ),
    ];
    let theme = Theme {
        styles: [
            ("operator", style("operator").into()),
            ("punctuation.special", style("punctuation.special").into()),
            (
                "punctuation.delimiter",
                style("punctuation.delimiter").into(),
            ),
        ]
        .into_iter()
        .collect(),
        ..Theme::default()
    };
    for &(source, expected) in cases {
        let doc = tokenize(&mut TypeScript::default(), source, Mode::Combined).unwrap();
        let rendered = byte_styles(compose(&doc, &theme).unwrap());
        let actual = doc
            .captures()
            .unwrap()
            .iter()
            .filter_map(|capture| {
                let range = capture.range.start as usize..capture.range.end as usize;
                let text = &source[range.clone()];
                if !matches!(text, "|" | "&" | "?" | ":" | "?.") {
                    return None;
                }
                let name = doc.metadata().capture_names[capture.kind.0 as usize];
                assert!(
                    rendered[range]
                        .iter()
                        .all(|style| *style == palette::style(name))
                );
                Some((text, name.strip_prefix("punctuation.").unwrap_or(name)))
            })
            .collect::<Vec<_>>();
        assert_eq!(actual, expected, "{source}");
    }
}

#[test]
fn distinguishes_missing_semantic_styles_from_missing_tokens() {
    let source =
        include_str!("../inputs/witnesses/capture-member-witness.ts").replace("\r\n", "\n");
    let input = tokenize(&mut TypeScript::default(), &source, Mode::Combined).unwrap();
    let types = input.metadata().legend.token_types;
    let kinds: Vec<_> = input
        .semantic_tokens()
        .iter()
        .filter_map(|token| {
            let range = token.range.start as usize..token.range.end as usize;
            (&source[range.clone()] == "run").then_some((range, types[token.kind.0 as usize]))
        })
        .collect();
    assert_eq!(
        kinds,
        [
            (25..28, "method"),
            (70..73, "property"),
            (122..125, "method"),
            (138..141, "property"),
        ]
    );

    let mut theme = Theme {
        document_style: style("base").into(),
        styles: [("property", style("property").into())]
            .into_iter()
            .collect(),
        ..Theme::default()
    };
    let mut expected = vec![theme.base_style(); source.len()];
    for property in [70..73, 138..141] {
        expected[property].fill(style("property"));
    }
    assert_eq!(byte_styles(compose(&input, &theme).unwrap()), expected);

    // Both kinds of call site use the function fallback when the theme
    // only defines the parent capture.
    theme.styles.insert("function", style("function").into());
    for method in [25..28, 122..125, 152..155, 159..162] {
        expected[method].fill(style("function"));
    }
    assert_eq!(byte_styles(compose(&input, &theme).unwrap()), expected);
    theme
        .styles
        .insert("function.method", style("function.method").into());
    for method in [25..28, 122..125, 152..155] {
        expected[method].fill(style("function.method"));
    }
    assert_eq!(byte_styles(compose(&input, &theme).unwrap()), expected);

    theme.semantic_rules.push((
        Selector::parse("method:typescript").unwrap(),
        style("semantic.method").into(),
    ));
    for method in [25..28, 122..125] {
        expected[method].fill(style("semantic.method"));
    }
    assert_eq!(byte_styles(compose(&input, &theme).unwrap()), expected);
}

#[test]
fn unstyled_regex_flags_keep_the_literal_style() {
    let source = r"const pattern = /[\/]+/gi;";
    let input = tokenize(&mut TypeScript::default(), source, Mode::Combined).unwrap();
    let theme = Theme {
        styles: [("string.regex", style("string.regex").into())]
            .into_iter()
            .collect(),
        ..Theme::default()
    };
    let rendered = byte_styles(compose(&input, &theme).unwrap());
    let literal = source.find('/').unwrap()..source.len() - 1;
    assert!(
        rendered[literal]
            .iter()
            .all(|rendered| *rendered == style("string.regex"))
    );
}
