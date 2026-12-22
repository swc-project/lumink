use super::support::{bindings, check_projections};

#[test]
fn nearest_binding_shadows_fields_only_inside_its_scope() {
    let source = r#"
        class Box {
          int read(int item) {
            print(this.item);
            { final item = 3; print("$item"); }
            return item;
          }
          final int item = 1;
        }
        void after() { print(item); }
    "#;
    assert_eq!(
        bindings(source, "item"),
        [
            ("parameter", 1),
            ("property", 2),
            ("variable", 3),
            ("variable", 2),
            ("parameter", 0),
            ("property", 3),
        ]
    );
}

#[test]
fn forward_names_and_type_parameters_stay_in_their_own_scopes() {
    let source = r#"
        final cb = later;
        void later<T>(T x) { final T value = x; print(value); }
        void other() { print(x); print(value); }
    "#;
    assert_eq!(
        bindings(source, "later"),
        [("function", 0), ("function", 1)]
    );
    assert_eq!(
        bindings(source, "T"),
        [
            ("typeParameter", 1),
            ("typeParameter", 0),
            ("typeParameter", 0)
        ]
    );
    assert_eq!(bindings(source, "x"), [("parameter", 1), ("parameter", 0)]);
    assert_eq!(
        bindings(source, "value"),
        [("variable", 3), ("variable", 2)]
    );
}

#[test]
fn small_and_indexed_scopes_resolve_the_same_names() {
    for extra in ["", "int a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p;"] {
        let source = format!(
            "class C {{
                int read(int item) => item + this.item + later;
                final int item = 1;
                {extra}
                final int later = 2;
            }}"
        );
        assert_eq!(
            bindings(&source, "item"),
            [
                ("parameter", 1),
                ("parameter", 0),
                ("property", 2),
                ("property", 3)
            ]
        );
        assert_eq!(
            bindings(&source, "later"),
            [("property", 2), ("property", 3)]
        );

        let receiver = format!(
            "class Owner {{ void run() {{}} {extra} }}
             void use(Owner obj) {{ {extra} print(obj.run); }}"
        );
        assert_eq!(bindings(&receiver, "run"), [("method", 1), ("method", 0)]);

        // Preserve the latest declaration even during an incomplete rename.
        let duplicate = format!("void f() {{ var x = 0; final x = 1; {extra} print(x); }}");
        assert_eq!(
            bindings(&duplicate, "x"),
            [("variable", 1), ("variable", 3), ("variable", 2)]
        );
    }
}

#[test]
fn named_arguments_do_not_declare_parameters() {
    let source = "void f({required int count}) { f(count: count); }";
    assert_eq!(
        bindings(source, "count"),
        [("parameter", 1), ("parameter", 4), ("parameter", 0)]
    );
}

#[test]
fn generic_callback_names_and_signature_types_have_different_scopes() {
    let source = r#"
        void apply(T convert<T extends num>(T arg)) {
          convert(1);
          print(arg);
          print(T);
        }
        void other() { print(convert); }
    "#;
    check_projections(source);
    assert_eq!(
        bindings(source, "convert"),
        [("parameter", 1), ("parameter", 0)]
    );
    assert_eq!(bindings(source, "arg"), [("parameter", 1)]);
    assert_eq!(
        bindings(source, "T"),
        [
            ("typeParameter", 0),
            ("typeParameter", 1),
            ("typeParameter", 0),
            ("type", 0)
        ]
    );
}
