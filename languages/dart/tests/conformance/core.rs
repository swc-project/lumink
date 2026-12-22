use lumink_core::Language;
use lumink_language_dart::{Dart, parser::span_text};

use super::support::{bindings, check_projections};

#[test]
fn implicit_core_classes_resolve_in_types_and_expressions() {
    let classes = "ArgumentError Comparable DateTime Duration Enum Error FormatException Function \
        Future IntegerDivisionByZeroException Iterable List Map Null Object Record Set StackTrace \
        StateError Stream String Symbol Type TypeError UnsupportedError Uri bool double int num";
    for name in classes.split_whitespace() {
        let source = format!("void f({name}? value) {{ print({name}); }}");
        assert_eq!(bindings(&source, name), [("class", 0); 2], "{name}");

        // Each class must have an independent visibility bit.
        let mut source = format!("import 'dart:core' show {name};\n");
        for (i, other) in classes.split_whitespace().enumerate() {
            source.push_str(&format!("{other}? x{i};\n"));
        }
        let tokens = Dart.collect_semantic_tokens(&source).unwrap();
        let visible: Vec<_> = tokens
            .iter()
            .filter(|t| Dart.metadata().legend.token_types[t.kind.0 as usize] == "class")
            .map(|t| span_text(&source, t.range))
            .collect();
        assert_eq!(visible, [name, name]);
    }

    let source = "FutureOr<int> f(Expect x) => int.parse('1');";
    assert_eq!(bindings(source, "int"), [("class", 0); 2]);
    for name in ["FutureOr", "Expect"] {
        assert_eq!(bindings(source, name), [("type", 0)]);
    }
}

#[test]
fn core_fallback_respects_bindings_and_function_type_syntax() {
    let source = r#"
        String f<String>(List value, String s) => s;
        typedef List = int;
        Function apply(Function Function(int) callback) => callback(1);
        int g(int String) => String;
        enum Enum { one }
        final e = Enum.one;
    "#;
    check_projections(source);
    assert_eq!(
        bindings(source, "String"),
        [
            ("typeParameter", 0),
            ("typeParameter", 1),
            ("typeParameter", 0),
            ("parameter", 1),
            ("parameter", 0),
        ]
    );
    assert_eq!(bindings(source, "List"), [("type", 0), ("type", 1)]);
    assert_eq!(bindings(source, "Function"), [("class", 0); 2]);
    assert_eq!(bindings(source, "Enum"), [("enum", 1), ("enum", 0)]);
}

#[test]
fn explicit_core_imports_combine_only_visible_classes() {
    let source = r#"
        import 'dart:core' show String, List show List, Map hide String;
        import "dart:core" show int;
        List<int> f(String s, Map m, Future value) => [];
    "#;
    check_projections(source);
    // The names in show and hide refer to the exported classes even when
    // a combinator removes them from the importing library's namespace.
    assert_eq!(bindings(source, "List"), [("class", 0); 3]);
    assert_eq!(
        bindings(source, "String"),
        [("class", 0), ("class", 0), ("type", 0)]
    );
    assert_eq!(bindings(source, "Map"), [("class", 0), ("type", 0)]);
    assert_eq!(bindings(source, "int"), [("class", 0); 2]);
    assert_eq!(bindings(source, "Future"), [("type", 0)]);
    assert_eq!(
        bindings("import 'dart:core' hide List; List f() => [];", "List"),
        [("class", 0), ("type", 0)]
    );
}

#[test]
fn core_prefixes_apply_only_to_direct_unshadowed_selectors() {
    let source = r#"
        import r'dart:core' as c show List, int;
        import 'other.dart' as other;
        c.List f(other.List x, List y, c.String z) => c /* a */ . /* b */ List.empty();
        void g(dynamic c) { c.List(); }
        void h() { c.int.parse('1'); other.c.List(); }
    "#;
    check_projections(source);
    assert_eq!(
        bindings(source, "List"),
        [
            ("class", 0),
            ("class", 0),
            ("type", 0),
            ("type", 0),
            ("class", 0),
            ("method", 0),
            ("method", 0),
        ]
    );
    assert_eq!(bindings(source, "String"), [("type", 0)]);
    assert_eq!(bindings(source, "int"), [("class", 0); 2]);
    assert_eq!(
        bindings("import 'dart:core' as _; List value;", "List"),
        [("type", 0)]
    );
}

#[test]
fn directive_names_do_not_resolve_to_lexical_declarations() {
    let source = r#"
        library foo.example;
        import 'other.dart' as other show List;
        export 'dart:core' hide List;
        void foo(List values, other.List otherValues) {}
    "#;
    assert_eq!(bindings(source, "foo"), [("function", 1)]);
    assert_eq!(
        bindings(source, "other"),
        [("namespace", 1), ("namespace", 0)]
    );
    assert_eq!(
        bindings(source, "List"),
        [("class", 0), ("class", 0), ("type", 0)]
    );
    let source = "import 'dart:core' show int; export 'dart:core' show String; String value;";
    assert_eq!(bindings(source, "String"), [("class", 0), ("type", 0)]);
}

#[test]
fn core_visibility_is_local_to_each_document_and_robust_during_edits() {
    let source = "import 'dart:core' as c show List, int; c.List<c.int> f() => c.List.empty();";
    for (i, _) in source.char_indices() {
        check_projections(&source[..i]);
    }
    let conditional = "import 'dart:core' if (dart.library.io) 'other.dart'; List value;";
    assert_eq!(bindings(conditional, "List"), [("type", 0)]);
    assert_eq!(bindings("List value;", "List"), [("class", 0)]);
}

#[test]
fn core_metadata_preserves_the_annotation_modifier_and_import_visibility() {
    let source = r#"
        @pragma('vm:prefer-inline')
        class C {
          @override String toString() => '🌱';
          void f() { call(override: true); }
        }
    "#;
    check_projections(source);
    assert_eq!(
        bindings(source, "override"),
        [("property", 16), ("parameter", 4)]
    );
    assert_eq!(bindings(source, "pragma"), [("class", 16)]);

    let source = r#"
        import 'dart:core' as c show override, pragma;
        import 'dart:core' hide override, pragma;
        import 'other.dart' as other;
        @c /* comment */ .override @c.pragma('a') class A {}
        @override @pragma('b') class B {}
        @other.override @other.c.pragma('c') class C {}
    "#;
    check_projections(source);
    for (name, imported, kind) in [
        ("override", ("variable", 1), "property"),
        ("pragma", ("class", 0), "class"),
    ] {
        assert_eq!(
            bindings(source, name),
            [
                imported,
                imported,
                (kind, 16),
                ("annotation", 0),
                ("annotation", 0),
            ]
        );
    }
    // A local class and constant reverse the roles of the two core names.
    let shadow =
        "@override() @pragma class A {} const pragma = 0; class override { const override(); }";
    assert_eq!(bindings(shadow, "override")[0], ("class", 16));
    assert_eq!(bindings(shadow, "pragma")[0], ("property", 18));
}

#[test]
fn metadata_resolves_local_types_constants_and_enum_members() {
    let source = r#"
        @Tag<int>(0)
        @E.red
        @E.alias
        @unknown
        enum E {
          @red @alias red;
          static const alias = red;
        }
        class Tag<T> { const Tag(T value); }
    "#;
    check_projections(source);
    assert_eq!(bindings(source, "Tag")[0], ("class", 16));
    assert_eq!(
        bindings(source, "E"),
        [("enum", 16), ("enum", 16), ("enum", 1)]
    );
    assert_eq!(
        bindings(source, "red"),
        [
            ("enumMember", 18),
            ("enumMember", 18),
            ("enumMember", 3),
            ("enumMember", 2),
        ]
    );
    assert_eq!(
        bindings(source, "alias"),
        [("property", 18), ("property", 18), ("property", 3),]
    );
    assert_eq!(bindings(source, "unknown"), [("annotation", 0)]);
}
