use super::support::{bindings, check_projections};

#[test]
fn tear_offs_require_an_explicit_receiver_type_and_a_method() {
    let source = r#"
        import 'other.dart' as p;
        class A<T> {
          T fun(T x) => x;
          T get data => throw 0;
        }
        class B extends A<int> {}
        void f(A<String> a, p.A b, B c, A Function() callback) {
          A<int> x = A<int>(), y = x;
          print(a.fun); print(x.fun); print(y.fun); print(c.fun);
          print(x.data); print(b.fun); print(callback.fun);
          { var x = b; print(x.fun); }
          print(x.other.fun);
        }
        void g<A>(A a) { print(a.fun); }
    "#;
    check_projections(source);
    assert_eq!(
        bindings(source, "fun"),
        [
            ("method", 1),
            ("method", 0),
            ("method", 0),
            ("method", 0),
            ("method", 0),
            ("property", 0),
            ("property", 0),
            ("property", 0),
            ("property", 0),
            ("property", 0),
        ]
    );
    assert_eq!(bindings(source, "data"), [("property", 1), ("property", 0)]);
}

#[test]
fn shorthand_uses_only_the_direct_initializer_expected_type() {
    let source = r#"
        void f() {
          Color a = /* 🌱 */ .red, b = .blue;
          Color? c = .red;
          Color d = choose(.red);
          Color e = .unknown;
          var other = .red;
        }
        enum Color { red, blue }
    "#;
    check_projections(source);
    assert_eq!(
        bindings(source, "red"),
        [
            ("enumMember", 2),
            ("enumMember", 2),
            ("property", 0),
            ("property", 0),
            ("enumMember", 3),
        ]
    );
    assert_eq!(
        bindings(source, "blue"),
        [("enumMember", 2), ("enumMember", 3)]
    );
    assert_eq!(bindings(source, "unknown"), [("property", 0)]);
}

#[test]
fn enum_values_resolve_through_their_owner_even_when_called() {
    let source = r#"
        void f() {
          E /* 🌱 */ .red<int>(1);
          E.red(2);
          print(E.blue);
          print(F.red);
          print(E.values);
          E.make();
        }
        enum E {
          red, blue, a, b, c, d, e;
          void call<T>(T x) {}
          static E make() => red;
        }
        enum F { green }
        void g(dynamic E, dynamic obj) { E.red(); print(E.blue); print(obj.E.red); }
    "#;
    check_projections(source);
    assert_eq!(
        bindings(source, "red"),
        [
            ("enumMember", 2),
            ("enumMember", 2),
            ("property", 0),
            ("enumMember", 3),
            ("enumMember", 2),
            ("method", 0),
            ("property", 0),
        ]
    );
    assert_eq!(
        bindings(source, "blue"),
        [("enumMember", 2), ("enumMember", 3), ("property", 0)]
    );
    assert_eq!(bindings(source, "values"), [("property", 0)]);
    assert_eq!(bindings(source, "make"), [("method", 0), ("method", 1)]);
}

#[test]
fn generic_signatures_accessors_and_operator_methods() {
    let source = r#"
      T identity<T>(T value) => value;
      class Slots {
        U convert<U>(U x) => x;
        int operator [](int i) => i;
        void operator []=(int i, int value) {}
        int get first => this[0];
        set first(int value) => this[0] = value;
        int result() => convert(identity(first));
      }
      void outside(T t, U u) { print(convert); }
    "#;
    for name in ["T", "U"] {
        assert_eq!(
            bindings(source, name),
            [
                ("typeParameter", 0),
                ("typeParameter", 1),
                ("typeParameter", 0),
                ("type", 0)
            ]
        );
    }
    for op in ["[]", "[]="] {
        assert_eq!(bindings(source, op), [("method", 1)]);
    }
    assert_eq!(
        bindings(source, "first"),
        [("property", 1), ("property", 1), ("property", 0)]
    );
    assert_eq!(bindings(source, "convert"), [("method", 1), ("method", 0)]);
    assert_eq!(
        bindings(source, "identity"),
        [("function", 1), ("function", 0)]
    );
}
