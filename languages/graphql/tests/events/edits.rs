use super::{ErrorKind, Event, EventKind, K, check_stream, compare, parse, recovered};

#[test]
fn commas_before_declaration_lists_stay_outside_the_list() {
    for gap in [",", ",,,,,,, ", ", # 注释\r\n , \u{feff}"] {
        for (head, body) in [
            ("query", "($i: Int, $j: Int) { f(i: $i) }"),
            ("query Q", "($i: Int, $j: Int) { f(i: $i) }"),
            ("type T { f", "(i: Int, j: Int): ID }"),
            ("directive @tag", "(i: Int, j: Int) on FIELD"),
        ] {
            let source = format!("{head}{gap}{body}");
            assert!(check_stream(&source).is_empty());
            compare("declaration trivia", &source);
        }
    }
}

#[test]
fn missing_type_preserves_the_next_declaration() {
    for (source, suffix) in [
        ("type T { a:   \n b: String c: Int }", "b: String c: Int }"),
        ("input I { a:   , # 😀\r\n b: Int = 2 }", "b: Int = 2 }"),
        (
            "type T { f(a:   , b: Int): ID next: Int }",
            "b: Int): ID next: Int }",
        ),
        ("type T { a:   \n b(id: ID!): T }", "b(id: ID!): T }"),
        ("type T { a: [   ] b: Int }", "] b: Int }"),
    ] {
        recovered(source, &source.replace("   ", " ID"), "", &[suffix]);
    }

    let catalog = include_str!("../inputs/catalog.graphql");
    let edited = catalog.replace("sku: String!", "sku:        ");
    let rest = &catalog[catalog.find("title: String!\n  description").unwrap()..];
    recovered(&edited, catalog, "", &[rest]);
}

#[test]
fn missing_closers_release_the_next_definition() {
    for (head, closing, tail) in [
        ("query A { node { id }", "}", "query B { y }"),
        ("query A { node { id", "}}", "fragment B on T { y }"),
        ("query A { node(x: [{a: 1}", "])}", "mutation B { y }"),
        ("type A { a: Int", "}", "type B { y: ID }"),
        ("schema { query: T", "}", "query B { y }"),
        ("enum A { X", "}", "extend type B { y: ID }"),
        ("type T { a: Int", "}", "directive @tag on FIELD"),
    ] {
        let gap = " ".repeat(closing.len());
        let source = format!("{head}{gap}\r\n# 字\r\n{tail}");
        let repaired = format!("{head}{closing}\r\n# 字\r\n{tail}");
        recovered(&source, &repaired, "", &["# 字", tail]);
    }
}

#[test]
fn a_chain_of_incomplete_operations_keeps_balanced_inner_fields() {
    let mut source = "query A { id\n".repeat(1_024);
    source.push_str("query Tail {\nquery Foo { text(value: \"}\") # }\n } }");
    let errors = check_stream(&source);
    assert_eq!(errors, vec![ErrorKind::Expected(K::RBrace); 1_024]);
    let mut operations = 0;
    let mut fields = Vec::new();
    parse(&source, &mut |event: Event| {
        if let EventKind::Token { owner, .. } = event.kind {
            match owner.parent {
                Some(K::OperationDefinition) if owner.kind == K::Name => operations += 1,
                Some(K::Field) => fields.push(event.text(&source)),
                _ => {}
            }
        }
    })
    .unwrap();
    assert_eq!(operations, 1_025);
    assert!(fields.ends_with(&["query", "Foo", "text"]));
}

#[test]
fn missing_argument_closer_releases_the_next_field() {
    let source = "query Q { f(x: 1 \n other { id } }";
    recovered(source, &source.replace("1 ", "1)"), "", &["other { id } }"]);

    let source = "query Q { f(\n x  1\n y: 2) other { id } }";
    recovered(
        source,
        &source.replace("x  ", "x: "),
        "",
        &["x", "1\n y: 2) other { id } }"],
    );
}

#[test]
fn headers_inside_balanced_groups_and_block_strings_keep_their_roles() {
    for source in [
        "query A { node { id }\nquery B { y } }",
        "query A {\nfragment B on T { y }\nquery B { y } }",
        "{ f(x: [A\n type B {y: 1}\n query C {z: 2}]) }",
        "{ f(x: \"\"\"text\r\nquery Later { id }\n\\\"\"\" 😀\n\"\"\") }",
        "\"\"\"docs\ntype B { y: ID }\n\"\"\"\ntype A { query: String }",
        "type T { query(arg: ID): String type: Int }",
    ] {
        assert!(check_stream(source).is_empty(), "{source}");
        compare("nested keywords", source);
    }
}

#[test]
fn keyword_fields_become_definitions_only_when_the_enclosing_brace_is_missing() {
    for tail in [
        "query { fragment }",
        "enum Direction @deprecated { NORTH WEST }",
        "query B { f_2(s: \"😀}\\\"\") # }\r\n g(s: \"\"\"[(\"\"\") }",
    ] {
        let balanced = format!("query A {{ id\n{tail} }}");
        assert!(check_stream(&balanced).is_empty());
        compare("balanced keyword fields", &balanced);

        let edited = format!("query A {{ id \n{tail}");
        let repaired = format!("query A {{ id}}\n{tail}");
        recovered(&edited, &repaired, "", &[tail]);
    }
}

#[test]
fn unterminated_block_strings_release_line_leading_definitions() {
    let call = "query Q { f(x: \"\"\"broken 😀     \r\nquery Later { id }";
    recovered(
        call,
        &call.replace("     ", "\"\"\")}"),
        "\"\"\"broken 😀     ",
        &["query Later { id }"],
    );
    let description = "\"\"\"broken\nstill text   \n  type B { y: ID }";
    recovered(
        description,
        &description.replace("   ", "\"\"\""),
        "\"\"\"broken\nstill text   ",
        &["type B { y: ID }"],
    );
}

#[test]
fn invalid_schema_and_enum_report_errors_without_losing_their_roles() {
    for source in ["schema {}", "enum E { true false null OTHER }"] {
        assert!(!check_stream(source).is_empty());
        compare("invalid declaration", source);
    }
}

#[test]
fn single_character_edits_preserve_boundaries() {
    let source = "query A, ($i: ID!) { a: f(x: [{s: \"\"\"😀\r\ntext\"\"\"}]) }\n\
                  type T { a: [ID!]! b: String }\nquery B { id }";
    for (offset, _) in source.char_indices() {
        let mut edited = source.to_owned();
        edited.remove(offset);
        check_stream(&edited);
        check_stream(&source[..offset]);
    }
}
