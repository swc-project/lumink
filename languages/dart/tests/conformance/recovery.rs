use super::support::{bindings, check_projections};

#[test]
fn cyclic_and_incomplete_bases_do_not_leak_into_later_bindings() {
    let source = "class A extends B { A(super.x) { print(x); } } class B extends A {} void kept(A a) { print(a.missing); }";
    for (i, _) in source.char_indices() {
        check_projections(&source[..i]);
    }
    assert_eq!(bindings(source, "kept"), [("function", 1)]);
    assert_eq!(bindings(source, "missing"), [("property", 0)]);
}

#[test]
fn recovery_preserves_following_bindings_and_ends_loop_scope() {
    for source in [
        include_str!("../inputs/missing-close.dart"),
        include_str!("../inputs/incomplete.dart"),
        "void f() { final bad = call(1,\n final ok = 42; print(ok); }",
        "void f() { var bad = [1,\n final ok = 42; print(ok); }",
        "void f() { var bad = '${x; final ok = 42; print(ok); }",
    ] {
        assert_eq!(
            bindings(source, "ok"),
            [("variable", 3), ("variable", 2)],
            "{source}"
        );
    }
    let source = "void f() { for (final item in items { print(item); } print(item); }";
    assert_eq!(bindings(source, "item"), [("variable", 3), ("variable", 2)]);
}

#[test]
fn an_unclosed_control_block_does_not_move_later_functions_into_the_class() {
    let source = include_str!(
        "../../../../parsers/dart/tests/fixtures/dart/pkg/front_end/parser_testcases/error_recovery/with_outline/typing_02.dart"
    );
    assert_eq!(bindings(source, "foo_method2"), [("method", 1)]);
    for name in ["toplevel_method1", "toplevel_method2"] {
        assert_eq!(bindings(source, name), [("function", 1)]);
    }

    // A balanced source can be formatted arbitrarily.
    let balanced = "class C {\n  void f() {\n    if (true) {\n}\n  }\n  void g() {}\n}";
    assert_eq!(bindings(balanced, "g"), [("method", 1)]);
}
