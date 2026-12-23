use super::support::{bindings, check_projections};

#[test]
fn pattern_fields_are_distinct_from_argument_labels_and_map_keys() {
    let source = r#"
        void f(dynamic v, String key) {
          if (v case Map(isEmpty: false)) { g(isEmpty: true); }
          if (v case (int x, $5: bool ok)) { print(ok); }
          if (v case {key: var value}) { print(value); }
        }
    "#;
    check_projections(source);
    assert_eq!(
        bindings(source, "isEmpty"),
        [("property", 0), ("parameter", 4)]
    );
    assert_eq!(bindings(source, "$5"), [("property", 0)]);
    assert_eq!(
        bindings(source, "key"),
        [("parameter", 1), ("parameter", 0)]
    );
}

#[test]
fn pattern_and_loop_bindings_do_not_escape() {
    let source = r#"
        void demo(dynamic input) {
          if (input case Point(:final x) when x > 0) { print(x); }
          else { print(x); }
          for (final y in input) print(y);
          print(y);
          final s = switch (input) { int z => z, _ => z };
        }
    "#;
    assert_eq!(
        bindings(source, "x"),
        [("variable", 3), ("variable", 2), ("variable", 2)]
    );
    assert_eq!(bindings(source, "y"), [("variable", 3), ("variable", 2)]);
    assert_eq!(bindings(source, "z"), [("variable", 1), ("variable", 0)]);
}

#[test]
fn typed_collection_patterns_bind_locals_with_their_declared_mutability() {
    let source = r#"void f(x) {
        var <int>[a, b] = x;
        final <String, int>{'k': k} = x;
        print([a, b, k]);
    }
    void g() { print([a, b, k]); }"#;
    for name in ["a", "b"] {
        assert_eq!(bindings(source, name), [("variable", 1), ("variable", 0)]);
    }
    assert_eq!(bindings(source, "k"), [("variable", 3), ("variable", 2)]);
    check_projections(source);
}

#[test]
fn collection_if_patterns_do_not_bind_the_else_element() {
    let source = "void f(x) { final items = [if (x case int n) ?.make(n) else ?.make(n)]; }";
    assert_eq!(bindings(source, "n"), [("variable", 1), ("variable", 0)]);
    check_projections(source);
}

#[test]
fn case_labels_do_not_shadow_values_or_leak_pattern_variables() {
    let source = r#"
        void f(Object input, int next) {
          switch (input) {
            case 0: continue next;
            next: again: case final (int,)? item when item != null:
              print(item);
              print(next);
              break;
            default: print(item);
          }
          print(next);
          print(item);
        }
    "#;
    check_projections(source);
    assert_eq!(
        bindings(source, "next"),
        [
            ("parameter", 1),
            ("label", 0),
            ("label", 1),
            ("parameter", 0),
            ("parameter", 0),
        ]
    );
    assert_eq!(bindings(source, "again"), [("label", 1)]);
    assert_eq!(
        bindings(source, "item"),
        [("variable", 3), ("variable", 2), ("variable", 2),]
    );
}
