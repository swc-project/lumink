use lumink_core::{Language, Mode, SyntaxMode, tokenize_with_syntax};
use lumink_language_dart::{Dart, parser::span_text};

use super::support::{bindings, check_projections};

#[test]
fn only_constructor_initializer_targets_skip_shadowing_parameters() {
    let source = r#"
        class C {
          C(int x, int y) : x = x, y = f(() { y = x; return y; }) {
            x = y;
          }
          final int x;
          int y;
        }
    "#;
    check_projections(source);
    assert_eq!(
        bindings(source, "x"),
        [
            ("parameter", 1),
            ("property", 2),
            ("parameter", 0),
            ("parameter", 0),
            ("parameter", 0),
            ("property", 3),
        ]
    );
    assert_eq!(
        bindings(source, "y"),
        [
            ("parameter", 1),
            ("property", 0),
            ("parameter", 0),
            ("parameter", 0),
            ("parameter", 0),
            ("property", 1),
        ]
    );
}

#[test]
fn initializer_target_and_value_share_syntax_but_resolve_separately() {
    let source = "class C { final int x; C(int x) : x = x; }";
    check_projections(source);
    let start = source.find("x = x").unwrap() as u32;
    let doc = tokenize_with_syntax(&mut Dart, source, Mode::SyntaxOnly, SyntaxMode::Zed).unwrap();
    let captures: Vec<_> = doc
        .captures()
        .unwrap()
        .iter()
        .filter(|c| c.range.start >= start && span_text(source, c.range) == "x")
        .map(|c| Dart.metadata().capture_names[c.kind.0 as usize])
        .collect();
    assert_eq!(captures, ["variable", "variable"]);
    assert_eq!(
        &bindings(source, "x")[2..],
        [("property", 2), ("parameter", 0)]
    );
}

#[test]
fn forwarded_parameter_is_visible_in_initializers_and_field_in_body() {
    let source = r#"
        class C extends B<int> {
          final int other;
          C(super.value) : other = value {
            print(value);
            print(() => value);
            { var value = 1; print(value); }
          }
        }
        class B<T> extends A<T> { B(super.value); }
        class A<T> { final T value; A(this.value); }
    "#;
    check_projections(source);
    assert_eq!(
        bindings(source, "value"),
        [
            ("parameter", 1),
            ("parameter", 0),
            ("property", 2),
            ("property", 2),
            ("variable", 1),
            ("variable", 0),
            ("parameter", 1),
            ("property", 3),
            ("parameter", 1),
        ]
    );
}

#[test]
fn forwarding_to_an_external_base_does_not_bind_the_parameter_in_the_body() {
    let source = "class A extends p.B { final int y; A(super.x) : y = x { print(x); } }";
    check_projections(source);
    assert_eq!(bindings(source, "x"), [("parameter", 1), ("parameter", 0)]);
}

#[test]
fn alias_types_and_concise_constructor_parameters_use_separate_scopes() {
    let source = r#"
        typedef (T, int) PairFactory<T>(T input);
        class C {
          final int value;
          new(int arg) : value = arg;
          new named(int arg) : value = arg + 1;
          void f(PairFactory<int> make) { print(arg); print(input); }
        }
    "#;
    assert_eq!(bindings(source, "PairFactory"), [("type", 1), ("type", 0)]);
    assert_eq!(
        bindings(source, "T"),
        [
            ("typeParameter", 0),
            ("typeParameter", 1),
            ("typeParameter", 0)
        ]
    );
    assert!(bindings(source, "new").is_empty());
    assert_eq!(bindings(source, "named"), [("method", 9)]);
    assert_eq!(bindings(source, "input"), [("parameter", 1)]);
    assert_eq!(
        bindings(source, "arg"),
        [
            ("parameter", 1),
            ("parameter", 0),
            ("parameter", 1),
            ("parameter", 0)
        ]
    );
}

#[test]
fn primary_parameters_and_fields_have_distinct_visibility_and_modifiers() {
    let source = r#"
        final seed = 1;
        class C.named(int seed, var int count, final int limit) {
          this : assert(seed > 0) { count += seed; print(() => seed); }
          factory(int n) = D;
          int read() => count + limit + seed;
        }
        class const D(final int n);
    "#;
    check_projections(source);
    assert_eq!(
        bindings(source, "seed"),
        [
            ("variable", 3),
            ("parameter", 1),
            ("parameter", 0),
            ("parameter", 0),
            ("parameter", 0),
            ("variable", 2)
        ]
    );
    assert_eq!(
        bindings(source, "count"),
        [("property", 1), ("property", 0), ("property", 0)]
    );
    assert_eq!(
        bindings(source, "limit"),
        [("property", 3), ("property", 2)]
    );
    assert_eq!(bindings(source, "named"), [("method", 9)]);
    assert_eq!(bindings(source, "n"), [("parameter", 1), ("property", 3)]);
}

#[test]
fn constructor_owners_names_and_redirects_have_distinct_roles() {
    let source = r#"
        class C<T> {
          C.named();
          C(): this.named();
          factory C.copy() = C<T>.named;
          int field = 0;
          C.init(int value): this.field = value;
          void f() { this.work(); }
          void work() {}
        }
        enum E { a.named(); const E.named(); }
        extension type View._(int x) { View(int x) : this._(x); }
        void f(int _) {}
    "#;
    check_projections(source);
    assert_eq!(
        bindings(source, "C"),
        [
            ("class", 1),
            ("class", 9),
            ("class", 9),
            ("class", 9),
            ("class", 0),
            ("class", 9),
        ]
    );
    assert_eq!(
        bindings(source, "named"),
        [
            ("method", 9),
            ("method", 8),
            ("method", 8),
            ("method", 0),
            ("method", 9),
        ]
    );
    assert_eq!(bindings(source, "E"), [("enum", 1), ("enum", 0)]);
    assert_eq!(bindings(source, "View"), [("type", 1), ("class", 0)]);
    assert_eq!(bindings(source, "_"), [("method", 9), ("method", 8)]);
    assert_eq!(
        bindings(source, "field"),
        [("property", 1), ("property", 0)]
    );
    assert_eq!(bindings(source, "work"), [("method", 0), ("method", 1)]);
}

#[test]
fn factory_targets_distinguish_import_prefixes_and_incomplete_names() {
    let source = r#"
        import 'other.dart' as p;
        abstract class A {
          factory A() = p.C;
          factory A.x() = p.C.named;
          factory A.y() = p.C<int>.named;
          factory A.z() = A.x;
          factory A.bad() = p.C.;
          void kept() {}
        }
    "#;
    check_projections(source);
    assert_eq!(bindings(source, "C"), [("type", 0); 4]);
    assert_eq!(bindings(source, "named"), [("method", 8); 2]);
    assert_eq!(bindings(source, "x"), [("method", 9), ("method", 8)]);
    assert_eq!(bindings(source, "kept"), [("method", 1)]);
    for (i, _) in source.char_indices() {
        check_projections(&source[..i]);
    }
}

#[test]
fn constructor_bodies_and_recovered_methods_retain_parameter_bindings() {
    let source = r#"
        class C {
          C(int n) : value = (() => n) { print(n); }
          C.cast(dynamic n) : value = n as int? { print(n); }
          final dynamic value;
        }
    "#;
    check_projections(source);
    assert_eq!(
        bindings(source, "n"),
        [
            ("parameter", 1),
            ("parameter", 0),
            ("parameter", 0),
            ("parameter", 1),
            ("parameter", 0),
            ("parameter", 0),
        ]
    );
    let edit = "class C { String broken(\nvoid kept(int x) { print(x); }";
    check_projections(edit);
    assert_eq!(bindings(edit, "kept"), [("method", 1)]);
    assert_eq!(bindings(edit, "x"), [("parameter", 1), ("parameter", 0)]);
}
