use lumink_parser_dart::{
    Binding, Comment, CommentKind, Event, EventKind as E, Group, Role, Sink, parse, parse_with,
    span_text,
};

fn events(source: &str) -> Vec<(E, &str)> {
    let mut result = Vec::new();
    parse(source, |e| result.push((e.kind, span_text(source, e.span))));
    result
}

fn validate(source: &str) {
    let mut end = 0;
    let mut stack = vec![];
    parse(source, |e| {
        let start = e.span.start as usize;
        assert!(
            end <= start && start <= e.span.end as usize,
            "{e:?} in {source:?}"
        );
        assert!(
            source[end..start]
                .trim_start_matches('\u{feff}')
                .trim()
                .is_empty()
        );
        let text = span_text(source, e.span);
        match e.kind {
            E::Begin(group) => stack.push(group),
            E::End(group) => assert_eq!(stack.pop(), Some(group)),
            E::Error => {}
            _ => assert!(!text.is_empty()),
        }
        end = e.span.end as usize;
    });
    assert!(stack.is_empty());
    assert!(
        source[end..]
            .trim_start_matches('\u{feff}')
            .trim()
            .is_empty()
    );
}

#[test]
fn custom_sink_uses_original_byte_coordinates() {
    #[derive(Default)]
    struct Recorder(Vec<Event>);
    impl Sink for Recorder {
        fn event(&mut self, e: Event) {
            self.0.push(e);
        }
    }
    let source = "\u{feff}#!/bin/dart\r\n/* 外 /* 🦀 */ */\n/// λ\nfinal answer = 42;";
    let mut sink = Recorder::default();
    parse_with(source, &mut sink as &mut dyn Sink);
    assert_eq!(sink.0[0].span.start, 3);
    assert_eq!(
        sink.0[0].kind,
        E::Comment {
            documentation: false,
            block: false
        }
    );
    assert_eq!(span_text(source, sink.0[1].span), "/* 外 /* 🦀 */ */");
    assert!(matches!(
        sink.0[2].kind,
        E::Comment {
            documentation: true,
            ..
        }
    ));
    let name = sink
        .0
        .iter()
        .find(|e| matches!(e.kind, E::Name(_)))
        .unwrap();
    assert_eq!(name.span.start as usize, source.find("answer").unwrap());
    validate(source);
}

#[test]
fn comment_sink_distinguishes_script_tags_and_documentation() {
    #[derive(Default)]
    struct Comments(Vec<CommentKind>);

    impl Sink for Comments {
        fn comment(&mut self, comment: Comment) {
            self.0.push(comment.kind);
        }

        fn event(&mut self, _: Event) {}
    }

    let source =
        "\u{feff}#!/bin/dart\r\n//// ordinary\n/// docs\n/* outer /* inner */ */ /** docs */";
    let mut comments = Comments::default();
    parse_with(source, &mut comments);
    assert_eq!(
        comments.0,
        [
            CommentKind::ScriptTag,
            CommentKind::Line,
            CommentKind::DocumentationLine,
            CommentKind::Block,
            CommentKind::DocumentationBlock,
        ]
    );
}

#[test]
fn long_names_strings_and_zero_width_interpolation_errors_keep_their_spans() {
    let name = format!("A{}", "x".repeat(255));
    let literal = format!("'{}'", "🌱".repeat(72));
    let input = format!("class {name} {{ {name}(); }} /* note */ final value = {literal};");
    validate(&input);
    let tokens = events(&input);
    assert!(tokens.contains(&(E::Name(Role::Declaration(Binding::Class)), &name)));
    assert!(tokens.contains(&(E::Name(Role::Declaration(Binding::ConstructorType)), &name)));
    assert!(tokens.contains(&(E::String, &literal)));
    assert!(!tokens.iter().any(|(kind, _)| *kind == E::Error));

    // An invalid dollar emits a zero-width error at the next string chunk's start.
    let tail = format!("{}'", "🌱".repeat(72));
    let broken = format!("final value = '${tail};");
    validate(&broken);
    let tokens = events(&broken);
    assert!(tokens.contains(&(E::Error, "")));
    assert!(tokens.contains(&(E::String, &tail)));
}

#[test]
fn leaf_sinks_keep_comments_errors_and_split_operators_in_source_order() {
    #[derive(Default)]
    struct Leaves {
        estimate: Option<usize>,
        events: Vec<Event>,
    }

    impl Sink for Leaves {
        fn reserve(&mut self, tokens: usize) {
            assert!(self.estimate.replace(tokens).is_none());
            assert!(self.events.is_empty());
        }

        fn wants_markers(&self) -> bool {
            false
        }

        fn comment(&mut self, comment: Comment) {
            self.events.push(comment.into());
        }

        fn event(&mut self, event: Event) {
            assert!(self.estimate.is_some());
            assert!(!matches!(event.kind, E::Comment { .. }));
            self.events.push(event);
        }
    }

    for source in [
        "",
        "// λ\nvoid f(){ /*a*/ print(x >> 1); } // 🐦",
        "final xs = [?.name];",
        "void f( { x = 💡; /* incomplete",
    ] {
        let mut expected = Vec::new();
        parse(source, |event| {
            if !event.span.is_empty() {
                expected.push(event);
            }
        });
        let mut leaves = Leaves::default();
        parse_with(source, &mut leaves as &mut dyn Sink);
        assert_eq!(leaves.estimate.unwrap() == 0, source.is_empty());
        assert_eq!(leaves.events, expected, "{source}");
    }
}

#[test]
fn whitespace_and_separators_preserve_literal_and_comment_boundaries() {
    assert!(events("\u{feff} \t\r\n\u{c}").is_empty());
    let source = "\u{feff} \t@tag\r\nvoid f() { g(#s,\u{c} k: ' ,;:#@ '); /* 🌱 , */ }\t \n";
    validate(source);
    let tokens = events(source);
    let delimiters: Vec<_> = tokens
        .iter()
        .filter_map(|&(kind, text)| (kind == E::Delimiter).then_some(text))
        .collect();
    assert_eq!(delimiters, ["@", "#", ",", ":", ";"]);
    assert!(tokens.contains(&(E::String, "' ,;:#@ '")));
    assert!(tokens.iter().any(|&(kind, text)| {
        matches!(kind, E::Comment { block: true, .. }) && text == "/* 🌱 , */"
    }));
}

#[test]
fn angles_are_committed_only_in_type_contexts() {
    let source = r#"void f() {
      g(a<b,c>(d)); g(a<b,c>-d);
      make<Map<String, List<int>>>();
      print(x >> 1); x >>>= 1;
      if (a < b && c >= d) print(f<int> != null);
    }"#;
    let tokens = events(source);
    let angles: Vec<_> = tokens
        .iter()
        .filter(|(_, s)| s.contains(['<', '>']))
        .copied()
        .collect();
    assert_eq!(
        angles,
        [
            (E::Bracket, "<"),
            (E::Bracket, ">"),
            (E::Operator, "<"),
            (E::Operator, ">"),
            (E::Bracket, "<"),
            (E::Bracket, "<"),
            (E::Bracket, "<"),
            (E::Bracket, ">"),
            (E::Bracket, ">"),
            (E::Bracket, ">"),
            (E::Operator, ">>"),
            (E::Operator, ">>>="),
            (E::Operator, "<"),
            (E::Operator, ">="),
            (E::Bracket, "<"),
            (E::Bracket, ">"),
        ]
    );
    validate(source);
}

#[test]
fn comparisons_cannot_pair_across_statement_boundaries() {
    let source = "void f() { a < b; c > d; use<List<int>>(d); }";
    let tokens = events(source);
    for name in ["a", "b", "c", "d"] {
        assert!(tokens.contains(&(E::Name(Role::Value), name)), "{name}");
    }
    let angles: Vec<_> = tokens
        .iter()
        .filter(|(_, s)| matches!(*s, "<" | ">"))
        .copied()
        .collect();
    assert_eq!(
        angles,
        [
            (E::Operator, "<"),
            (E::Operator, ">"),
            (E::Bracket, "<"),
            (E::Bracket, "<"),
            (E::Bracket, ">"),
            (E::Bracket, ">"),
        ]
    );
    assert!(!tokens.iter().any(|(kind, _)| *kind == E::Error));
    validate(source);
}

#[test]
fn comparisons_before_shifts_preserve_operand_and_selector_roles() {
    let source = r#"void f() {
        call(b < c, d < e, 1 >> (2));
        call(obj.field < c, d < e, f < g, as >>> (2));
        obj.method<Map<String, List<int>>>(x);
    }"#;
    let tokens = events(source);
    for (name, role) in [
        ("b", Role::Value),
        ("field", Role::Property),
        ("as", Role::Value),
        ("method", Role::Method),
    ] {
        assert!(tokens.contains(&(E::Name(role), name)), "{name}");
    }
    let operators: Vec<_> = tokens
        .iter()
        .filter_map(|(kind, text)| (*kind == E::Operator).then_some(*text))
        .collect();
    assert_eq!(operators, ["<", "<", ">>", "<", "<", "<", ">>>"]);
    assert_eq!(
        tokens
            .iter()
            .filter(|(kind, _)| *kind == E::Begin(Group::TypeArguments))
            .count(),
        3
    );
    assert!(!tokens.iter().any(|(kind, _)| *kind == E::Error));
    validate(source);
}

#[test]
fn only_collection_entry_prefixes_split_question_period() {
    let source = r#"void f(x, items, keep) {
        final values = [?.field, ? .field, x?.field, if (keep) ?.get() else ?.other,
            for (var v in items) ?.get(v)];
        final lookup = {?.key: ?.value, x?.key: x?.value};
    }"#;
    let tokens = events(source);
    let punctuation: Vec<_> = tokens
        .iter()
        .filter_map(|(kind, text)| match kind {
            E::Operator | E::Delimiter if text.contains(['?', '.']) => Some(*text),
            _ => None,
        })
        .collect();
    assert_eq!(
        punctuation,
        [
            "?", ".", "?", ".", "?.", "?", ".", "?", ".", "?", ".", "?", ".", "?", ".", "?.", "?."
        ]
    );
    assert!(tokens.contains(&(E::Name(Role::Method), "get")));
    assert!(tokens.contains(&(E::Name(Role::Property), "field")));
    assert!(!tokens.iter().any(|(kind, _)| *kind == E::Error));
    validate(source);
}

#[test]
fn interpolation_resumes_the_right_literal() {
    let source = r#"final s = r"$raw" """λ $a$b ${"nested ${{'x': 2}['x']}"} \$ \u{1F600}
        $this""";"#;
    let tokens = events(source);
    assert!(tokens.contains(&(E::String, "r\"$raw\"")));
    assert!(tokens.contains(&(E::Name(Role::Value), "a")));
    assert!(tokens.contains(&(E::Name(Role::Value), "b")));
    assert!(tokens.contains(&(E::Keyword, "this")));
    assert!(tokens.contains(&(E::Escape, r"\u{1F600}")));
    assert_eq!(
        tokens
            .iter()
            .filter(|(e, _)| *e == E::Begin(Group::Interpolation))
            .count(),
        5
    );
    assert!(!tokens.iter().any(|(e, _)| *e == E::Error));
    validate(source);
}

#[test]
fn vector_boundaries_preserve_comments_and_string_modes() {
    for len in 0..=32 {
        let padding = "a".repeat(len);
        let line = format!("//{padding}🌱");
        let block = format!("/*{padding}/*nested*/λ*/");
        let raw = format!("r'{padding}$name\\n'");
        let source = format!(
            "{line}\r\n{block} final s = {raw} \"{padding}🌱$name\\n\" '''{padding}\nλ''';"
        );
        let tokens = events(&source);
        let comments: Vec<_> = tokens
            .iter()
            .filter_map(|&(kind, text)| matches!(kind, E::Comment { .. }).then_some(text))
            .collect();
        assert_eq!(comments, [line.as_str(), block.as_str()]);
        assert!(tokens.contains(&(E::String, &raw)));
        assert!(tokens.contains(&(E::Name(Role::Value), "name")));
        assert!(tokens.contains(&(E::Escape, "\\n")));
        assert!(tokens.contains(&(E::String, &format!("'''{padding}\nλ'''"))));
        assert!(!tokens.iter().any(|(kind, _)| *kind == E::Error));
        validate(&source);
    }
}

#[test]
fn numbers_do_not_consume_cascades_or_selectors() {
    let values = events("final nums = [.5e2, 0xff_A, 1_000.5e-3, 1..abs(), 3.isEven];");
    let numbers = values
        .iter()
        .filter_map(|(e, s)| (*e == E::Number).then_some(*s))
        .collect::<Vec<_>>();
    assert_eq!(numbers, [".5e2", "0xff_A", "1_000.5e-3", "1", "3"]);
    assert!(values.contains(&(E::Operator, "..")));
}

#[test]
fn type_and_pattern_roles_are_distinct() {
    let source = r#"typedef Pair = (int, {int right});
    extension type Id(int code) {}
    String show(Object o, String Function(int value) format) =>
      switch (o) { Id(:final code) when code > 0 => format(code), _ => '' };"#;
    let tokens = events(source);
    for (name, kind) in [
        ("Pair", Binding::TypeAlias),
        ("right", Binding::Field { readonly: true }),
        ("Id", Binding::Extension),
        ("code", Binding::Field { readonly: true }),
        ("value", Binding::Parameter),
        ("format", Binding::Parameter),
        ("code", Binding::Variable { readonly: true }),
    ] {
        assert!(
            tokens.contains(&(E::Name(Role::Declaration(kind)), name)),
            "{name}"
        );
    }
    assert!(!tokens.iter().any(|(e, _)| *e == E::Error));
}

#[test]
fn truncated_and_mismatched_groups_retain_following_tokens() {
    for source in [
        "void edit() { final a = f([1); final ok = 42;",
        "void edit() { final a = '🌍\n final ok = 42;",
        "void edit() { f(x; final ok = 42; }",
        "void edit() { var x = ; final ok = 42; }",
    ] {
        validate(source);
        let tokens = events(source);
        assert!(tokens.iter().any(|(e, _)| *e == E::Error));
        assert!(tokens.contains(&(
            E::Name(Role::Declaration(Binding::Variable { readonly: true })),
            "ok"
        )));
    }
}

#[test]
fn a_missing_pattern_brace_does_not_end_the_surrounding_switch_early() {
    let source = r#"void f(x) {
  switch (x) {
    case ({'foo': int()):
      break;
  }
  final kept = x;
}"#;
    let tokens = events(source);
    let end = tokens
        .iter()
        .position(|(e, _)| *e == E::End(Group::Switch))
        .unwrap();
    assert_eq!(tokens[end - 1], (E::Bracket, "}"));
    assert_eq!(tokens[end + 1], (E::Keyword, "final"));
    assert_eq!(tokens.iter().filter(|(e, _)| *e == E::Error).count(), 1);
    validate(source);
}

#[test]
fn pathological_depth_degrades_to_lexical_events() {
    for (open, close) in [("(", ")"), ("[", "]"), ("List<", ">"), ("'${", "}'")] {
        let source = format!(
            "final x = {}0{}; final ok = 42;",
            open.repeat(10_000),
            close.repeat(10_000)
        );
        validate(&source);
        let tokens = events(&source);
        assert!(tokens.iter().any(|(e, _)| *e == E::Error));
        assert!(tokens.contains(&(E::Number, "42")));
    }
}

#[test]
fn arbitrary_edit_fragments_make_progress() {
    let pieces = [
        " ", "\n", "🦋", "var ", "final ", "class ", "void ", "if ", "case ", "switch ", "as ",
        "is ", "for ", "return ", "when ", ":", ";", "=>", "=", "x", "Function", "@", "(", ")",
        "{", "}", "[", "]", "<", ">>", "!", "?", ".", ",", "'${", "$", "'", "/*", "*/",
    ];
    let mut seed = 7u32;
    for _ in 0..4096 {
        let mut source = String::new();
        for _ in 0..48 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            source.push_str(pieces[seed as usize % pieces.len()]);
        }
        validate(&source);
    }
}

#[test]
fn operator_declarations_distinguish_generics_and_indexing() {
    let source = r#"class Slots {
      int operator [](int i) => 0;
      void operator []=(int i, int n) {}
      int operator >>(int n) => n;
      int operator<T>(T x) => 0;
      final empty = [];
    }"#;
    let tokens = events(source);
    let operators = tokens
        .iter()
        .filter_map(|(e, t)| (*e == E::Name(Role::Declaration(Binding::Operator))).then_some(*t))
        .collect::<Vec<_>>();
    assert_eq!(operators, ["[]", "[]=", ">>"]);
    assert!(tokens.contains(&(E::Name(Role::Declaration(Binding::Method)), "operator")));
    assert!(tokens.contains(&(E::Bracket, "[")));
    assert!(tokens.contains(&(E::Bracket, "]")));
    assert!(!tokens.iter().any(|(e, _)| *e == E::Error));
    validate(source);
    validate("class C { int operator [/* edit */](int i) => i; }");
}

#[test]
fn context_distinguishes_casts_from_calls_and_record_types_from_conditions() {
    let source = r#"class C {
      int as(int x, int y) => x + y;
      void f(dynamic a, int b) {
        (int, int)? pair = a as (int, int);
        (a.value == 0) ? a : b..toString();
        print(as(1, 2));
        print(({1: 2}));
      }
    }"#;
    let tokens = events(source);
    assert!(tokens.contains(&(E::Name(Role::Declaration(Binding::Method)), "as")));
    assert!(tokens.contains(&(E::Name(Role::Call), "as")));
    assert!(tokens.contains(&(E::Keyword, "as")));
    assert!(!tokens.contains(&(E::Begin(Group::Record), "")));
    assert_eq!(
        tokens
            .iter()
            .filter(|(kind, _)| *kind == E::Begin(Group::RecordType))
            .count(),
        2
    );
    assert!(!tokens.iter().any(|(kind, _)| *kind == E::Error));
    validate(source);
}

#[test]
fn function_type_introducers_are_distinct_from_class_references() {
    let source = "Function f(Function Function(int) cb, int Function<T>(T) g) => cb(1);";
    let functions: Vec<_> = events(source)
        .into_iter()
        .filter_map(|(kind, text)| (text == "Function").then_some(kind))
        .collect();
    assert_eq!(
        functions,
        [
            E::Name(Role::Type),
            E::Name(Role::Type),
            E::Keyword,
            E::Keyword
        ]
    );
    validate(source);
}

#[test]
fn constructor_events_separate_the_owner_suffix_and_target() {
    let source = r#"
        @p.pragma('a') class C<T> {
          C.named();
          C(): this.named();
          factory C.copy() = p.C<T>.named;
          new local();
          C.init(): this.field = other.named();
        }
    "#;
    validate(source);
    let tokens = events(source);
    let names = |role| {
        tokens
            .iter()
            .filter_map(|(kind, text)| (*kind == E::Name(role)).then_some(*text))
            .collect::<Vec<_>>()
    };
    assert!(tokens.contains(&(E::Begin(Group::TypeBody(Binding::Class)), "")));
    assert_eq!(names(Role::Declaration(Binding::ConstructorType)), ["C"; 4]);
    assert_eq!(
        names(Role::Declaration(Binding::Constructor)),
        ["named", "copy", "local", "init"]
    );
    assert_eq!(names(Role::ConstructorTarget), ["named"; 2]);
    assert_eq!(names(Role::ThisMember), ["field"]);
    assert_eq!(names(Role::Method), ["named"]);
    assert_eq!(names(Role::Annotation), ["p"]);
    assert_eq!(names(Role::AnnotationMember), ["pragma"]);
}

#[test]
fn binding_events_preserve_declarators_and_distinguish_initializer_and_pattern_fields() {
    let source = r#"
        class C extends Base<int> {
          final int x;
          C(super.id, int x) : x = x {
            Item<T> a = one, b = two;
            if (a case Item(key: var value)) { send(key: value); }
          }
        }
    "#;
    validate(source);
    let tokens = events(source);
    for (name, role) in [
        ("Base", Role::Superclass),
        ("id", Role::Declaration(Binding::SuperParameter)),
        ("x", Role::InitializerField),
        ("x", Role::Value),
        ("key", Role::PatternField),
        ("key", Role::Label),
    ] {
        assert!(tokens.contains(&(E::Name(role), name)));
    }
    let mut declarations = vec![];
    let mut in_list = false;
    for (kind, text) in tokens {
        match kind {
            E::Begin(Group::TypedDeclaration) => in_list = true,
            E::End(Group::TypedDeclaration) => in_list = false,
            E::Name(Role::Declaration(Binding::Variable { .. })) if in_list => {
                declarations.push(text);
            }
            _ => {}
        }
    }
    assert_eq!(declarations, ["a", "b"]);
}

#[test]
fn invalid_bases_and_representation_fields_retain_their_recovery_roles() {
    let source = "class A extends void {} extension type E(int super.x) {} class B extends p.A {}";
    validate(source);
    let tokens = events(source);
    assert!(tokens.contains(&(E::Keyword, "void")));
    assert!(tokens.contains(&(
        E::Name(Role::Declaration(Binding::Field { readonly: true })),
        "x"
    )));
    assert!(
        !tokens
            .iter()
            .any(|(kind, _)| *kind == E::Name(Role::Superclass))
    );
}

#[test]
fn built_in_identifiers_in_recursive_calls_match_the_declared_methods() {
    let source = include_str!(
        "../../../tests/languages/dart/inputs/upstream/pkg/front_end/parser_testcases/general/built_in_identifier_class_methods.dart"
    );
    let tokens = events(source);
    let names = |role| {
        tokens
            .iter()
            .filter_map(|(kind, name)| (*kind == E::Name(role)).then_some(*name))
            .collect::<Vec<_>>()
    };
    let methods = names(Role::Declaration(Binding::Method));
    assert_eq!(methods.len(), 20);
    assert_eq!(names(Role::Call), methods);

    let literals = events("bool f<T>() => T != dynamic && T != Function;");
    assert!(literals.contains(&(E::Name(Role::Type), "dynamic")));
    assert!(literals.contains(&(E::Name(Role::Type), "Function")));
}

#[test]
fn variance_is_contextual_and_does_not_consume_the_parameter_name() {
    let source = "class Box<in I, @tag out O, inout T, out extends I, inout> {}";
    let tokens = events(source);
    let parameters = tokens
        .iter()
        .filter_map(|(kind, name)| {
            (*kind == E::Name(Role::Declaration(Binding::TypeParameter))).then_some(*name)
        })
        .collect::<Vec<_>>();
    assert_eq!(parameters, ["I", "O", "T", "out", "inout"]);
    for word in ["in", "out", "inout"] {
        assert!(tokens.contains(&(E::Keyword, word)));
    }
    assert!(!tokens.iter().any(|(kind, _)| *kind == E::Error));
}

#[test]
fn closures_collections_and_comparisons_use_the_expression_boundary() {
    let source = r#"void f(bool ok, dynamic x) {
        final id = <T extends num>(T arg) => arg;
        final entries = [if (ok) <String, Object?>{'x': x}];
        g(x < C, C > []);
        g(x < (this), C > (x));
        () async { await id(1); }();
        ok ? x = id(2) : null;
        ok ? id(3) : id(4);
        if (x is int ? true : false) print(x);
    }"#;
    let tokens = events(source);
    for group in [Group::TypeParameters, Group::TypeArguments] {
        assert_eq!(
            tokens
                .iter()
                .filter(|(kind, _)| *kind == E::Begin(group))
                .count(),
            1
        );
    }
    assert_eq!(
        tokens.iter().filter(|t| **t == (E::Operator, "<")).count(),
        2
    );
    assert!(tokens.contains(&(E::Name(Role::Declaration(Binding::TypeParameter)), "T")));
    assert!(tokens.contains(&(E::Keyword, "async")));
    let declared = tokens
        .iter()
        .filter_map(|(kind, name)| matches!(kind, E::Name(Role::Declaration(_))).then_some(*name))
        .collect::<Vec<_>>();
    assert_eq!(declared, ["f", "ok", "x", "id", "T", "arg", "entries"]);
    assert!(!tokens.iter().any(|(kind, _)| *kind == E::Error));
    validate(source);
}

#[test]
fn records_after_annotations_and_legacy_formals_keep_their_names() {
    let source = r#"class C {
        @override
        ({List<int> values})? read() => null;
        @tag(1, 2) static (int, int) other() => (1, 2);
        late (int, int) pair;
        Future<void> Function() async {}
        void f(int Function(), [int callback(int x)?]) {}
        static() {}
        late() {}
        bool operator <(C other) => true;
    }"#;
    let tokens = events(source);
    for name in ["read", "other", "Function", "static", "late"] {
        assert!(
            tokens.contains(&(E::Name(Role::Declaration(Binding::Method)), name)),
            "{name}"
        );
    }
    for name in ["Function", "callback", "x"] {
        assert!(
            tokens.contains(&(E::Name(Role::Declaration(Binding::Parameter)), name)),
            "{name}"
        );
    }
    assert!(tokens.contains(&(E::Name(Role::Declaration(Binding::Operator)), "<")));
    assert!(tokens.contains(&(
        E::Name(Role::Declaration(Binding::Field { readonly: false })),
        "pair"
    )));
    assert!(!tokens.iter().any(|(kind, _)| *kind == E::Error));
    validate(source);
}

#[test]
fn pattern_operands_and_guards_keep_their_expression_roles() {
    let source = r#"void f(dynamic input, int key) {
        var {(key): a, 'b': b} = input;
        {'a': a, 'b': b} = input;
        if (input case (int,)? _) print(input);
        switch (input) {
            case _<int>(): break;
            case const (C<int>.named(42)): break;
            case _ when key + () => 0: break;
        }
        final value = switch (input) {
            const (() => 0) => 0,
            _ when () => 1,
        };
    }"#;
    let tokens = events(source);
    assert_eq!(
        tokens
            .iter()
            .filter(|(kind, _)| *kind == E::Begin(Group::TypeArguments))
            .count(),
        2
    );
    assert!(tokens.contains(&(E::Begin(Group::RecordType), "")));
    let vars = tokens
        .iter()
        .filter_map(|(kind, name)| {
            matches!(kind, E::Name(Role::Declaration(Binding::Variable { .. }))).then_some(*name)
        })
        .collect::<Vec<_>>();
    assert_eq!(vars, ["a", "b", "value"]);
    assert!(!tokens.iter().any(|(kind, _)| *kind == E::Error));
    validate(source);
}

#[test]
fn a_new_signature_survives_an_unfinished_declaration_or_expression() {
    for before in [
        "hello",
        "const foo",
        "class",
        "Future<List<>>",
        "[",
        r#"void f() { print("${("#,
        "int f(x) => switch (x) { _ => 0, }",
    ] {
        let source = format!("{before}\nvoid afterEdit(int kept) {{ print(kept); }}");
        validate(&source);
        let tokens = events(&source);
        assert!(
            tokens.contains(&(E::Name(Role::Declaration(Binding::Function)), "afterEdit")),
            "{before}"
        );
        assert!(tokens.contains(&(E::Name(Role::Declaration(Binding::Parameter)), "kept")));
        assert!(
            !tokens
                .iter()
                .any(|(kind, name)| *name == "void" && *kind != E::Keyword)
        );
    }
    for open in ["/*", "\"\"\"", "r'''"] {
        let source = format!("{open}\nvoid inside() {{}}");
        validate(&source);
        assert!(
            !events(&source)
                .iter()
                .any(|(kind, _)| matches!(kind, E::Name(_)))
        );
    }
}
