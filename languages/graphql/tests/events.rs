#[path = "events/adapter.rs"]
mod adapter;
#[path = "events/apollo.rs"]
mod apollo;
#[path = "events/edits.rs"]
mod edits;

use adapter::Adapter;
use apollo::Apollo;
use lumink_core::{ByteRange, Capture, Mode, SyntaxMode, tokenize_with_syntax};
use lumink_language_graphql::Graphql;
use swc_next_graphql_parser::{ErrorKind, EventKind, SyntaxKind as K, parse, span_text};

fn compare(name: &str, source: &str) {
    compare_ranges(name, source, source, |_| true);
}

fn compare_ranges(name: &str, source: &str, reference: &str, include: impl Fn(ByteRange) -> bool) {
    fn compare_rows<T: std::fmt::Debug + PartialEq>(
        name: &str,
        syntax: SyntaxMode,
        mut expected: impl Iterator<Item = T>,
        actual: impl Iterator<Item = T>,
    ) {
        let mut count = 0;
        for row in actual {
            assert_eq!(expected.next(), Some(row), "{name} {syntax:?} row {count}");
            count += 1;
        }
        assert_eq!(expected.next(), None, "{name} {syntax:?} row {count}");
        assert_ne!(count, 0, "{name} {syntax:?}");
        eprintln!("{name} {syntax:?} {count} rows");
    }

    for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
        let baseline =
            tokenize_with_syntax(&mut Adapter(Apollo), reference, Mode::Combined, syntax).unwrap();
        let actual = tokenize_with_syntax(&mut Graphql, source, Mode::Combined, syntax).unwrap();
        assert!(actual.semantic_tokens().is_empty());
        assert_eq!(
            actual.metadata().capture_names,
            baseline.metadata().capture_names
        );
        if let Some(expected) = baseline.captures() {
            let keep = |c: &&Capture| include(c.range);
            compare_rows(
                name,
                syntax,
                expected.iter().filter(keep),
                actual.captures().unwrap().iter().filter(keep),
            );
        } else {
            compare_rows(
                name,
                syntax,
                baseline
                    .vscode_syntax()
                    .unwrap()
                    .runs()
                    .filter(|(r, _)| include(*r)),
                actual
                    .vscode_syntax()
                    .unwrap()
                    .runs()
                    .filter(|(r, _)| include(*r)),
            );
        }
    }
}

// Independently of the projections, verify balanced boundaries, monotone
// byte offsets and a lossless partition of every non-whitespace byte.
fn check_stream(source: &str) -> Vec<ErrorKind> {
    let mut stack = Vec::new();
    let mut end = 0;
    let mut errors = Vec::new();
    let whitespace = |s: &str| {
        s.chars()
            .all(|c| matches!(c, ' ' | '\n' | '\r' | '\t' | '\u{feff}'))
    };
    parse(source, |event| {
        assert!(event.span.start >= end);
        assert!(whitespace(span_text(source, end..event.span.start)));
        let raw = span_text(source, event.span);
        assert_eq!(
            raw.is_empty(),
            !matches!(event.kind, EventKind::Token { .. })
        );
        end = event.span.end;
        match event.kind {
            EventKind::Start(region) => stack.push(region),
            EventKind::End(region) => assert_eq!(stack.pop(), Some(region)),
            EventKind::Error(kind) => errors.push(kind),
            EventKind::Token { .. } => {}
        }
    });
    assert!(whitespace(&source[end as usize..]));
    assert!(stack.is_empty());
    errors
}

#[test]
fn every_fixture_matches_the_tree_projection() {
    for input in lumink_test_support::fixtures::inputs(env!("CARGO_MANIFEST_DIR"), "", &["graphql"])
    {
        let errors = check_stream(&input.source);
        assert_eq!(
            !errors.is_empty(),
            input.name == "recovery.graphql",
            "{} {errors:?}",
            input.name
        );
        compare(&input.name, &input.source);
    }
}

#[test]
fn comments_separate_roles_without_belonging_to_names() {
    let source = "\u{feff}query # op\r\n Q($ # 😀\r\n id: [[ID!]]!) @ # d\r\n skip(if: false) { a # name\n : item(i: $id) ... # ref\n F }\nfragment F on T { id }";
    assert!(check_stream(source).is_empty());
    compare("comments", source);
}

#[test]
fn schema_extensions_and_nested_defaults() {
    let source = r#"
        extend schema @key { subscription: Root }
        extend interface A implements & B & C { n("id" id: [[Int!]]! = [[1, 2]]): ID! }
        directive @tag(x: [Input] = [{n: 1.2e-3, text: "hi"}]) repeatable on | FIELD | QUERY
        extend enum E { "new" NEW @tag }
        extend union U = | A | B
    "#;
    assert!(check_stream(source).is_empty());
    compare("extensions", source);
}

#[test]
fn directive_extensions_highlight_the_extended_name_and_its_directives() {
    let source = "extend directive @tag @meta";
    assert!(check_stream(source).is_empty());

    let zed =
        tokenize_with_syntax(&mut Graphql, source, Mode::SyntaxOnly, SyntaxMode::Zed).unwrap();
    let types: Vec<_> = zed
        .captures()
        .unwrap()
        .iter()
        .filter(|c| zed.metadata().capture_names[c.kind.0 as usize] == "type")
        .map(|c| span_text(source, c.range))
        .collect();
    assert_eq!(types, ["@", "tag", "@", "meta"]);

    let vscode =
        tokenize_with_syntax(&mut Graphql, source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap();
    let directives: Vec<_> = vscode
        .vscode_syntax()
        .unwrap()
        .runs()
        .filter(|(_, stack)| stack.contains("entity.name.function.directive.graphql"))
        .map(|(span, _)| span_text(source, span))
        .collect();
    assert_eq!(directives, ["@tag", "@meta"]);
}

#[test]
fn directive_locations_are_contextual() {
    let source = "
        directive @example on QUERY | MUTATION | SUBSCRIPTION | FIELD |
            FRAGMENT_DEFINITION | FRAGMENT_SPREAD | INLINE_FRAGMENT |
            VARIABLE_DEFINITION | SCHEMA | SCALAR | OBJECT | FIELD_DEFINITION |
            ARGUMENT_DEFINITION | INTERFACE | UNION | ENUM | ENUM_VALUE |
            INPUT_OBJECT | INPUT_FIELD_DEFINITION
        query QUERY { FIELD: query }
    ";
    assert!(check_stream(source).is_empty());
    compare("directive locations", source);
    let errors = check_stream("directive @example on UNKNOWN");
    assert!(errors.contains(&ErrorKind::Expected(K::DirectiveLocation)));
}

#[test]
fn partial_input_and_unexpected_characters() {
    let source = "query Q($x: [Int!]!) { item(x: [{s: \"café😀\"}, $x], b: \"\"\"a \\\"\"\" b\"\"\") # 字\r\n }";
    for end in source.char_indices().map(|(i, _)| i).chain([source.len()]) {
        let prefix = &source[..end];
        check_stream(prefix);
        for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
            tokenize_with_syntax(&mut Graphql, prefix, Mode::Combined, syntax).unwrap();
        }
    }

    let source = "{ bad(a: 1e+, b: \"\\q😀\r\n) 💥 ok } query Next { id }";
    let errors = check_stream(source);
    assert!(errors.contains(&ErrorKind::InvalidString));
    assert!(errors.contains(&ErrorKind::InvalidNumber));
    assert!(errors.contains(&ErrorKind::Unexpected));
    let document =
        tokenize_with_syntax(&mut Graphql, source, Mode::Combined, SyntaxMode::Zed).unwrap();
    let captures = document.captures().unwrap();
    assert!(captures.iter().any(|capture| {
        &source[capture.range.start as usize..capture.range.end as usize] == "Next"
            && document.metadata().capture_names[capture.kind.0 as usize] == "variable"
    }));
}

#[test]
fn deep_nesting_recovers_at_the_next_definition() {
    let source = format!(
        "{{ f(v: {}1{}) }} scalar Tail",
        "[".repeat(10_000),
        "]".repeat(10_000)
    );
    assert_eq!(check_stream(&source), [ErrorKind::NestingLimit]);
    let mut found = false;
    parse(&source, |event| {
        if let EventKind::Token { owner, .. } = event.kind
            && owner.parent == Some(K::ScalarTypeDefinition)
        {
            found = span_text(&source, event.span) == "Tail";
        }
    });
    assert!(found);
}

#[test]
fn string_escapes_preserve_the_original_bytes() {
    let source = r#"{ f(text: "\u{1F4A9} \uD83D\uDCA9 💩", block: """a \""" b""") }"#;
    assert!(check_stream(source).is_empty());
    compare("escapes", source);

    for escape in [r"\u{}", r"\u{110000}", r"\uD800", r"\uDEAD", r"\u123"] {
        let source = format!(r#"{{ f(text: "{escape}") }}"#);
        assert_eq!(check_stream(&source), [ErrorKind::InvalidString]);
    }
}

#[test]
fn diagnostics_follow_trivia_even_in_nested_constants() {
    let source = "input T { n: [Int!] = [1, # invalid variable\r\n $x] }";
    assert_eq!(check_stream(source), [ErrorKind::Unexpected]);

    let source = "type T { a: 日本語 b: ID! broken c: String }";
    assert!(!check_stream(source).is_empty());
    let mut names = Vec::new();
    parse(source, |event| {
        if let EventKind::Token { owner, .. } = event.kind
            && owner.parent == Some(K::FieldDefinition)
        {
            names.push(span_text(source, event.span));
        }
    });
    assert_eq!(names, ["a", "b", "broken", "c"]);
}

// Compare intact portions against a valid edit of the same byte length.
// Apollo only sees valid syntax. Compare complete ranges and scope stacks,
// including any layer that starts before the selected text.
fn recovered(source: &str, repaired: &str, invalid: &str, intact: &[&str]) {
    assert_eq!(source.len(), repaired.len());
    assert!(!check_stream(source).is_empty());
    assert!(check_stream(repaired).is_empty());
    assert_eq!(
        apollo_parser::Parser::new(repaired).parse().errors().len(),
        0
    );
    let mut rejected = String::new();
    parse(source, |event| {
        if let EventKind::Token { kind: K::Error, .. } = event.kind {
            rejected.push_str(span_text(source, event.span));
        }
    });
    assert_eq!(rejected, invalid);
    let windows = intact
        .iter()
        .map(|text| {
            let start = source.find(text).unwrap();
            let end = start + text.len();
            assert_eq!(&repaired[start..end], *text);
            ByteRange::from(start as u32..end as u32)
        })
        .collect::<Vec<_>>();
    let overlaps = |span: ByteRange| {
        windows
            .iter()
            .any(|w| span.start < w.end && w.start < span.end)
    };
    compare_ranges("recovery", source, repaired, overlaps);
}

#[test]
fn broken_list_string_releases_the_next_definition() {
    let source = "extend schema @link(import: [\"@key\", \"@external])\r\n# 車\r\ntype Vehicle @key(fields: \"id\") { id: ID!, type: String }";
    recovered(
        source,
        &source.replace("external", "externa\""),
        "\"@external])",
        &["# 車\r\ntype Vehicle @key(fields: \"id\") { id: ID!, type: String }"],
    );
}

#[test]
fn value_recovery_keeps_keyword_arguments_and_enum_values() {
    let source = "{ f(a: [type Vehicle], type: true) }";
    assert!(check_stream(source).is_empty());
    compare("keyword values", source);

    let source = "{ f(a: [\"xx \n type Vehicle], type: true) }";
    recovered(
        source,
        &source.replace("xx ", "xx\""),
        "\"xx ",
        &["type Vehicle], type: true) }"],
    );
    let source = "{ f(a: \"bad \r\n type: true) }";
    recovered(
        source,
        &source.replace("bad ", "bad\""),
        "\"bad ",
        &["type: true) }"],
    );
    let source = "{ f(a: [\"\\q\"\n type Vehicle {x: 1}]) }";
    recovered(
        source,
        &source.replace("\\q", "\\n"),
        "\"\\q\"",
        &["type Vehicle {x: 1}]) }"],
    );
}

#[test]
fn broken_object_string_returns_the_last_brace_to_the_outer_object() {
    let source =
        "mutation { create(draft: { name: [{ value: \"my store }]\n  }) { name(locale: \"en\") } }";
    recovered(
        source,
        &source.replace("store ", "store\""),
        "\"my store }]",
        &["}) { name(locale: \"en\") } }"],
    );

    let source = "{ f(a: [[\"x ]\r\n ] # close\r\n ) next }";
    recovered(
        source,
        &source.replace("x ]", "x\"]"),
        "\"x ]",
        &["] # close\r\n ) next }"],
    );
}

#[test]
fn broken_default_string_leaves_the_type_closer_intact() {
    let source = "type Person { picture(url: String = \"https://例.test/): Url\n}\nscalar Tail";
    recovered(
        source,
        &source.replace("/):", "\"):"),
        "\"https://例.test/): Url",
        &["}\nscalar Tail"],
    );
}

#[test]
fn malformed_list_types_retain_delimiters_and_field_roles() {
    let source = "type List { field: [] @coolDirective deepError: [[[Item Type]]] next: Int }";
    let repaired = source
        .replace(": []", ":[T]")
        .replace("Item Type", "Item     ");
    recovered(
        source,
        &repaired,
        "Type",
        &["] @coolDirective deepError: [[[Item", "]]] next: Int }"],
    );
    let source = "type List { a: [Item \n next: Int }";
    recovered(
        source,
        &source.replace("Item ", "Item]"),
        "",
        &["next: Int }"],
    );
    let source = "type List { a: [Item Bad Name # ]\r\n ]! next(id: ID): Int }";
    recovered(
        source,
        &source.replace("Bad Name", "        "),
        "BadName",
        &["]! next(id: ID): Int }"],
    );
}

#[test]
fn multibyte_type_errors_leave_subsequent_fields_intact() {
    let source = "type Query { a: 日本語 b: 中文 c: String }";
    recovered(
        source,
        "type Query { a: Int       b: String c: String }",
        "日本語中文",
        &["b:", "c: String }"],
    );
    let mut errors = Vec::new();
    parse(source, |event| {
        if let EventKind::Error(kind) = event.kind {
            errors.push((event.span.start, kind));
        }
    });
    assert_eq!(
        errors,
        [
            (16, ErrorKind::Expected(K::Ident)),
            (29, ErrorKind::Expected(K::Ident))
        ]
    );
}
