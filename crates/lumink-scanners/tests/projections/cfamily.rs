use super::{captures, check_prefixes, stacks};
use lumink_core::{InvalidOutput, Language};
use lumink_scanners::{
    c::C, cpp::Cpp, cuda::Cuda, objective_c::ObjectiveC, objective_cpp::ObjectiveCpp,
    opencl::OpenCl,
};

#[test]
fn c_and_cpp_use_distinct_operator_vocabularies() {
    let source = "int f(int x, int y) { return sum(&x, x & y); }";
    for (tokens, scope) in [
        (stacks(C, source), "keyword.operator.c"),
        (stacks(Cpp, source), "keyword.operator.bitwise.cpp"),
    ] {
        let ampersands: Vec<_> = tokens
            .iter()
            .filter(|(word, _)| *word == "&")
            .map(|(_, scopes)| *scopes.last().unwrap())
            .collect();
        assert_eq!(ampersands, [scope, scope]);
    }
    let runs = stacks(C, "mask >>= n; mask ^= bit; n += 1;");
    for op in [">>=", "^="] {
        assert!(runs.contains(&(
            op,
            vec!["source.c", "keyword.operator.assignment.compound.bitwise.c"]
        )));
    }
    assert!(runs.contains(&(
        "+=",
        vec!["source.c", "keyword.operator.assignment.compound.c"]
    )));
}

#[test]
fn header_names_and_directive_marks_have_distinct_boundaries() {
    let source = "#include <stdio.h>";
    assert_eq!(
        captures(C, source),
        [
            ("#include", "keyword.preproc"),
            ("#include", "preproc"),
            ("<stdio.h>", "string")
        ]
    );
    let meta = "meta.preprocessor.include.c";
    let include = "keyword.control.directive.include.c";
    let path = "string.quoted.other.lt-gt.include.c";
    assert_eq!(
        stacks(C, source),
        [
            (
                "#",
                vec![
                    "source.c",
                    meta,
                    include,
                    "punctuation.definition.directive.c"
                ]
            ),
            ("include", vec!["source.c", meta, include]),
            (" ", vec!["source.c", meta]),
            (
                "<",
                vec![
                    "source.c",
                    meta,
                    path,
                    "punctuation.definition.string.begin.c"
                ]
            ),
            ("stdio.h", vec!["source.c", meta, path]),
            (
                ">",
                vec![
                    "source.c",
                    meta,
                    path,
                    "punctuation.definition.string.end.c"
                ]
            ),
        ]
    );
}

#[test]
fn replacement_text_has_local_nesting_and_logical_lines() {
    let source = "#define F(x) ((x) + \\\r\n  1\r\n#error can't build\r\nint ok;";
    assert_eq!(
        captures(C, source),
        [
            ("#define", "keyword.preproc"),
            ("#define", "preproc"),
            ("F", "variable"),
            ("F", "constant"),
            ("F", "function.special"),
            ("(", "punctuation.bracket"),
            ("x", "variable"),
            (")", "punctuation.bracket"),
            ("#error", "keyword.preproc"),
            ("#error", "preproc"),
            ("can't build", "preproc"),
            ("int", "type"),
            ("ok", "variable"),
            (";", "punctuation.delimiter")
        ]
    );
    let runs = stacks(C, source);
    let meta = "meta.preprocessor.macro.c";
    assert!(runs.contains(&(
        "x",
        vec!["source.c", meta, "variable.parameter.preprocessor.c"]
    )));
    assert!(runs.contains(&(
        "\\",
        vec![
            "source.c",
            meta,
            "constant.character.escape.line-continuation.c"
        ]
    )));
    assert!(runs.contains(&("1", vec!["source.c", meta, "constant.numeric.decimal.c"])));
    assert!(runs.contains(&("int", vec!["source.c", "storage.type.built-in.primitive.c"])));
    let condition = captures(Cpp, "#if defined(FOO) && BAR\n#endif\n");
    assert!(condition.contains(&("FOO", "constant.macro")));
    assert!(!condition.contains(&("BAR", "constant.macro")));
}

#[test]
fn function_parameters_and_body_use_the_selected_grammar() {
    let source = "int f(int n) { return n + 1; }";
    assert_eq!(
        captures(C, source),
        [
            ("int", "type"),
            ("f", "variable"),
            ("f", "function"),
            ("(", "punctuation.bracket"),
            ("int", "type"),
            ("n", "variable"),
            (")", "punctuation.bracket"),
            ("{", "punctuation.bracket"),
            ("return", "keyword.control"),
            ("n", "variable"),
            ("+", "operator"),
            ("1", "number"),
            (";", "punctuation.delimiter"),
            ("}", "punctuation.bracket"),
        ]
    );
    let c = stacks(C, source);
    assert!(c.contains(&(
        "n",
        vec![
            "source.c",
            "meta.function.c",
            "meta.function.definition.parameters.c",
            "variable.parameter.probably.c"
        ]
    )));
    assert!(c.contains(&(
        "return",
        vec!["source.c", "meta.block.c", "keyword.control.c"]
    )));
    let cpp = stacks(Cpp, source);
    let function = "meta.function.definition.cpp";
    assert!(cpp.contains(&(
        "n",
        vec![
            "source.cpp",
            function,
            "meta.head.function.definition.cpp",
            "meta.function.definition.parameters",
            "meta.parameter.cpp",
            "variable.parameter.cpp"
        ]
    )));
    assert!(cpp.contains(&(
        "return",
        vec![
            "source.cpp",
            function,
            "meta.body.function.definition.cpp",
            "keyword.control.return.cpp"
        ]
    )));
}

#[test]
fn typedefs_members_and_labels_override_spelling_based_guesses() {
    let src = "typedef struct Node\n{ int x; } Node;\nNode *p; done: p->size_t = p->free();";
    let z = captures(C, src);
    for pair in [
        ("x", "property"),
        ("done", "label"),
        ("size_t", "property"),
        ("free", "function"),
    ] {
        assert!(z.contains(&pair), "{z:?}");
    }
    assert_eq!(
        z.iter().filter(|pair| **pair == ("Node", "type")).count(),
        3
    );
    assert!(stacks(C, src).contains(&("size_t", vec!["source.c", "variable.other.member.c"])));
}

#[test]
fn literals_stop_at_the_real_terminator() {
    let raw = r#"u8R"tag(a)"b)tag""#;
    assert_eq!(
        captures(Cpp, raw),
        [
            (raw, "string"),
            ("tag", "punctuation.delimiter"),
            ("(", "punctuation.bracket"),
            (")", "punctuation.bracket"),
            ("tag", "punctuation.delimiter")
        ]
    );
    assert!(!captures(C, raw).contains(&(raw, "string")));
    let open = "R\"tag(未完\n// text";
    assert_eq!(
        captures(Cpp, open),
        [
            (open, "string"),
            ("tag", "punctuation.delimiter"),
            ("(", "punctuation.bracket")
        ]
    );
    let s = r#"L'\x41' "a\n\\\u1234" 0x1.8p-2f 0b1010'0101U 1'000'000 42_km"#;
    assert_eq!(
        captures(Cpp, s),
        [
            ("L'\\x41'", "string"),
            ("\\x41", "string.escape"),
            (r#""a\n\\\u1234""#, "string"),
            ("\\n", "string.escape"),
            ("\\\\", "string.escape"),
            ("\\u1234", "string.escape"),
            ("0x1.8p-2f", "number"),
            ("0b1010'0101U", "number"),
            ("1'000'000", "number"),
            ("42", "number"),
            ("_km", "operator"),
        ]
    );
    assert_eq!(
        stacks(C, "0x2Au"),
        [
            ("0x", vec!["source.c", "keyword.other.unit.hexadecimal.c"]),
            ("2A", vec!["source.c", "constant.numeric.hexadecimal.c"]),
            ("u", vec!["source.c", "keyword.other.unit.suffix.integer.c"]),
        ]
    );
}

#[test]
fn isolated_cpp_template_scopes_cover_only_the_parameters() {
    let scope = "meta.template.definition.cpp";
    for (header, isolated) in [
        ("template<typename T>", true),
        ("template <typename T> \t\r\nvoid visit(T);", true),
        ("template<typename T> void visit(T);", false),
        ("template<typename T> // declaration follows", false),
        ("template<\n  typename T\n>\nvoid visit(T);", false),
    ] {
        let runs = stacks(Cpp, header);
        for token in ["template", "<", "typename", "T", ">"] {
            let (_, stack) = runs.iter().find(|(word, _)| *word == token).unwrap();
            assert_eq!(
                stack.contains(&scope),
                !isolated || matches!(token, "typename" | "T"),
                "{header:?} {token}"
            );
        }
        let tokens = captures(Cpp, header);
        assert!(tokens.contains(&("<", "operator")));
        assert!(tokens.contains(&(">", "operator")));
        check_prefixes(Cpp, header);
    }
    assert!(
        stacks(Cpp, "template<>")
            .iter()
            .all(|(_, scopes)| !scopes.contains(&scope))
    );
}

#[test]
fn template_delimiters_follow_the_host_dialect() {
    let source = "template<typename T>\nvoid visit(T);";
    assert!(stacks(Cuda, source).contains(&(
        "<",
        vec![
            "source.cuda-cpp",
            "punctuation.section.angle-brackets.start.template.definition.cuda-cpp"
        ]
    )));
    assert!(stacks(ObjectiveCpp, source).contains(&(
        "<",
        vec![
            "source.objcpp",
            "template.definition.objcpp",
            "meta.template.angle-brackets.start.objcpp"
        ]
    )));
}

#[test]
fn template_and_qualified_calls_keep_function_roles() {
    let z = captures(
        Cpp,
        "template<class T> T add(T a, T b) {return a+b;}\nstd::vector<int> v; std::move(v); add<int>(1,2);",
    );
    for pair in [
        ("template", "keyword"),
        ("T", "type"),
        ("std", "namespace"),
        ("vector", "type"),
        ("move", "function.call"),
        ("int", "type.builtin"),
    ] {
        assert!(z.contains(&pair), "{z:?}");
    }
    assert_eq!(z.iter().filter(|p| **p == ("add", "function")).count(), 2);
    let z = captures(
        Cpp,
        "int final = 1; bool override = false; struct S final { virtual void f() override; };",
    );
    for name in ["final", "override"] {
        assert!(z.contains(&(name, "variable")));
        assert!(z.contains(&(name, "keyword")));
    }
    assert_eq!(captures(Cpp, "a <=> b")[1], ("<=>", "operator.spaceship"));
    for source in ["p->read()", "p.read<int>()"] {
        let z = captures(Cpp, source);
        assert!(
            z.windows(2)
                .any(|pair| pair == [("read", "property"), ("read", "function")])
        );
    }
}

#[test]
fn initializer_scopes_end_after_nested_calls_and_braces() {
    let source = "void f() {\r\n\tauto result = combine(Point{1}, fetch());\n    use(result);\n}";
    check_prefixes(Cpp, source);
    let runs = stacks(Cpp, source);
    let assignment = "meta.assignment.cpp";
    let in_assignment = |token| {
        runs.iter()
            .any(|(word, stack)| *word == token && stack.contains(&assignment))
    };
    for token in ["\t", "auto", "combine", "fetch"] {
        assert!(in_assignment(token), "{token:?}");
    }
    assert!(!in_assignment(";"));
    assert!(!in_assignment("use"));
    assert!(runs.contains(&(
        "result",
        vec![
            "source.cpp",
            "meta.function.definition.cpp",
            "meta.body.function.definition.cpp",
            assignment,
            assignment,
            "variable.lower-case.cpp",
            "variable.other.assignment.cpp",
        ]
    )));
    assert!(
        !stacks(Cpp, "return x == y;")
            .iter()
            .any(|(_, stack)| stack.contains(&assignment))
    );
}

#[test]
fn cpp_parameter_and_specifier_scopes_do_not_leak_into_expressions() {
    let src = "[[maybe_unused]] constexpr bool valid(lib::View v) noexcept { return noexcept(lib::read(v)); }";
    let runs = stacks(Cpp, src);
    let leaves = |token| {
        runs.iter()
            .filter(|(word, _)| *word == token)
            .map(|(_, stack)| *stack.last().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        leaves("maybe_unused"),
        ["entity.other.attribute.maybe_unused.cpp"]
    );
    assert_eq!(
        leaves("lib"),
        [
            "entity.name.scope-resolution.parameter.cpp",
            "entity.name.scope-resolution.cpp"
        ]
    );
    assert_eq!(
        leaves("noexcept"),
        [
            "storage.modifier.specifier.functional.post-parameters.noexcept.cpp",
            "keyword.operator.cpp"
        ]
    );
    let runs = stacks(Cpp, "static_assert(valid(0));");
    assert!(runs.contains(&(
        ")",
        vec![
            "source.cpp",
            "punctuation.section.arguments.end.bracket.round.static-assert.cpp"
        ]
    )));
    assert!(runs.contains(&(
        ")",
        vec![
            "source.cpp",
            "punctuation.section.arguments.end.bracket.round.function.call.cpp"
        ]
    )));
}

#[test]
fn objective_c_declarations_scope_properties_and_selectors() {
    let source = "@interface Foo : NSObject\n@property (nonatomic, copy) NSString *name;\n- (void)show:(id)value;\n@end";
    let z = captures(ObjectiveC, source);
    for pair in [
        ("@interface", "keyword"),
        ("Foo", "type"),
        ("NSObject", "type"),
        ("NSString", "type"),
        ("copy", "constant"),
        (",", "punctuation.delimiter"),
        ("name", "property"),
        ("-", "keyword.function"),
        ("show", "method"),
        ("value", "parameter"),
        ("@end", "keyword"),
    ] {
        assert!(z.contains(&pair), "{z:?}");
    }
    let runs = stacks(ObjectiveC, source);
    let interface = "meta.interface-or-protocol.objc";
    let body = "meta.scope.interface.objc";
    assert!(runs.contains(&(
        "copy",
        vec![
            "source.objc",
            interface,
            body,
            "meta.property-with-attributes.objc",
            "keyword.other.property.attribute.objc"
        ]
    )));
    assert!(runs.contains(&(
        "NSString",
        vec!["source.objc", interface, body, "support.class.cocoa.objc"]
    )));
    assert!(runs.contains(&("end", vec!["source.objc", interface, "storage.type.objc"])));
    let typed = captures(
        ObjectiveC,
        "@interface Shape\n@property id<Drawable> child;\n@end\nid local;",
    );
    assert!(typed.contains(&("child", "property")));
    assert!(!typed.contains(&("Drawable", "property")));
    assert!(!typed.contains(&("local", "property")));
}

#[test]
fn objective_method_signatures_end_before_the_body() {
    let source = "@implementation Pair\n+ (id)from:(id)left to:(id)right { return left; }\n@end";
    let runs = stacks(ObjectiveC, source);
    let implementation = [
        "source.objc",
        "meta.implementation.objc",
        "meta.scope.implementation.objc",
        "meta.function-with-body.objc",
    ];
    for (word, suffix) in [
        (
            "to",
            [
                "meta.function.objc",
                "entity.name.function.name-of-parameter.objc",
            ],
        ),
        (
            "{",
            [
                "meta.block.objc",
                "punctuation.section.block.begin.bracket.curly.objc",
            ],
        ),
        ("return", ["meta.block.objc", "keyword.control.objc"]),
    ] {
        assert!(runs.contains(&(word, [&implementation[..], &suffix].concat())));
    }
    let prototype = stacks(
        ObjectiveC,
        "@interface Pair\n+ (id)from:(id)left to:(id)right;\n@end",
    );
    assert!(
        !prototype
            .iter()
            .any(|(_, stack)| stack.contains(&"meta.function-with-body.objc"))
    );
    check_prefixes(ObjectiveC, source);
}

#[test]
fn objective_dictionaries_keep_keys_and_values_in_expression_context() {
    let source = r#"id f() { return @{key: flag ? @"x" : @"y", @"z": @{}}[key]; }"#;
    let z = captures(ObjectiveC, source);
    assert!(!z.contains(&("key", "label")));
    assert!(
        z.windows(2)
            .any(|pair| pair == [(r#"@"x""#, "string"), ("@", "punctuation.special")])
    );
    let runs = stacks(ObjectiveC, source);
    assert!(runs.contains(&(
        ":",
        vec![
            "source.objc",
            "meta.block.objc",
            "keyword.operator.ternary.objc"
        ]
    )));
    assert!(runs.contains(&(
        "[",
        vec![
            "source.objc",
            "meta.block.objc",
            "meta.bracket.square.access.objc",
            "punctuation.definition.begin.bracket.square.objc"
        ]
    )));
    assert!(
        runs.iter()
            .all(|(_, stack)| !stack.contains(&"punctuation.separator.colon.objc"))
    );
    check_prefixes(ObjectiveC, source);
}

#[test]
fn objective_cpp_control_flow_starts_a_statement_after_the_condition() {
    let source = "void f() { while (ok()) { if (p[i]) [obj set:x forKey:(id)key]; } get()[i]; }";
    let z = captures(ObjectiveCpp, source);
    assert!(z.contains(&("obj", "variable")));
    assert!(z.contains(&("set", "method.call")));
    assert!(z.contains(&("forKey", "method.call")));
    let runs = stacks(ObjectiveCpp, source);
    assert!(runs.contains(&(
        "id",
        vec![
            "source.objcpp",
            "meta.block.objcpp",
            "meta.bracketed.objcpp",
            "meta.function-call.objcpp",
            "meta.parens.objcpp",
            "storage.type.id.objcpp"
        ]
    )));
    assert_eq!(
        runs.iter()
            .filter(|(t, s)| *t == "[" && s.contains(&"meta.bracket.square.access.objcpp"))
            .count(),
        2
    );
    check_prefixes(ObjectiveCpp, source);
}

#[test]
fn objective_cpp_keeps_namespace_and_member_roles() {
    let source = "lib::List list; list.count();";
    let runs = stacks(ObjectiveCpp, source);
    let access = "punctuation.separator.namespace.access.objcpp";
    assert!(runs.contains(&(
        "lib",
        vec!["source.objcpp", access, "entity.scope.name.objcpp"]
    )));
    assert!(runs.contains(&("::", vec!["source.objcpp", access, access])));
    let z = captures(ObjectiveCpp, source);
    assert!(z.windows(3).any(|triple| triple
        == [
            (".", "punctuation.delimiter"),
            ("count", "function"),
            ("count", "property")
        ]));
    assert!(
        captures(Cpp, source)
            .windows(2)
            .any(|pair| pair == [("count", "property"), ("count", "function")])
    );
}

#[test]
fn objective_messages_and_cpp_scope_resolution_can_coexist() {
    let source = r#"[self show:@"hello %@"]"#;
    let runs = stacks(ObjectiveC, source);
    assert!(runs.contains(&(
        "%@",
        vec![
            "source.objc",
            "meta.bracketed.objc",
            "meta.function-call.objc",
            "string.quoted.double.objc",
            "constant.other.placeholder.objc"
        ]
    )));
    let source = "auto s = [[obj alloc] init]; std::move(s);";
    let z = captures(ObjectiveCpp, source);
    for pair in [
        ("alloc", "method.call"),
        ("init", "constructor"),
        ("move", "function.call"),
    ] {
        assert!(z.contains(&pair), "{z:?}");
    }
    assert!(!captures(Cpp, source).contains(&("init", "constructor")));
    assert!(!captures(ObjectiveC, source).contains(&("move", "function.call")));
    assert!(stacks(ObjectiveCpp, source).contains(&(
        "alloc",
        vec![
            "source.objcpp",
            "meta.bracketed.objcpp",
            "meta.bracketed.objcpp",
            "meta.function-call.objcpp",
            "support.function.any-method.objcpp"
        ]
    )));
}

#[test]
fn kernel_launch_delimiters_are_distinct_from_cpp_shifts() {
    let source = "f<<<1, 64>>>(x);";
    assert_eq!(
        captures(Cuda, source),
        [
            ("f", "variable"),
            ("f", "function"),
            ("<<<", "punctuation.bracket"),
            ("1", "number"),
            (",", "punctuation.delimiter"),
            ("64", "number"),
            (">>>", "punctuation.bracket"),
            ("(", "punctuation.bracket"),
            ("x", "variable"),
            (")", "punctuation.bracket"),
            (";", "punctuation.delimiter"),
        ]
    );
    assert!(!captures(Cpp, source).contains(&("<<<", "punctuation.bracket")));
    let kernel = "__global__ void f(int *x) { x[threadIdx.x] += 1; }";
    let z = captures(Cuda, kernel);
    assert!(z.contains(&("threadIdx", "variable.builtin")));
    assert!(z.contains(&("x", "property")));
    assert!(stacks(Cuda, kernel).contains(&(
        "__global__",
        vec![
            "source.cuda-cpp",
            "meta.function.definition.cuda-cpp",
            "storage.modifier.__global__.cuda-cpp"
        ]
    )));
}

#[test]
fn opencl_vector_and_work_item_names_stay_local_to_kernels() {
    let source = "__kernel void f(__global float4 *dst){ dst[get_global_id(0)] = 0; }";
    let z = captures(OpenCl, source);
    assert!(z.contains(&("__kernel", "keyword")));
    assert!(z.contains(&("float4", "type")));
    assert!(z.contains(&("get_global_id", "function.builtin")));
    assert!(!captures(C, source).contains(&("get_global_id", "function.builtin")));
    assert!(stacks(OpenCl, "color.s01").contains(&(
        "color",
        vec!["source.opencl", "variable.other.object.access.cpp"]
    )));
    assert!(stacks(OpenCl, source).contains(&(
        "float4",
        vec![
            "source.opencl",
            "meta.function.definition.cpp",
            "meta.head.function.definition.cpp",
            "meta.function.definition.parameters",
            "meta.parameter.cpp",
            "storage.type.opencl",
            "storage.type.built-in.opencl"
        ]
    )));
}

#[test]
fn unfinished_groups_and_multibyte_text_leave_balanced_layers() {
    fn check(lang: impl Language<Error = InvalidOutput> + Copy) {
        let source =
            "/* 名 */\r\n#define 宏(a) \\\r\n  x(a)\r\nint f(const char *s) { return p->call(\"β\\";
        let z = captures(lang, source);
        assert!(z.contains(&("宏", "function.special")));
        assert!(z.contains(&("\"β\\", "string")));
        assert!(stacks(lang, source).iter().any(|(t, _)| *t == "β"));
    }
    check(C);
    check(Cpp);
    check(ObjectiveC);
    check(ObjectiveCpp);
    check(Cuda);
    check(OpenCl);
}

#[test]
fn objective_cpp_distinguishes_lambdas_from_messages() {
    let source = "auto f = [](id obj) -> Widget { return [obj build]; };";
    let z = captures(ObjectiveCpp, source);
    assert!(z.contains(&("Widget", "type")));
    assert!(z.contains(&("build", "method.call")));
    assert!(!z.contains(&("obj", "method.call")));
}

#[test]
fn array_access_wraps_the_object_without_changing_its_zed_role() {
    assert_eq!(
        captures(C, "a[i]"),
        [
            ("a", "variable"),
            ("[", "punctuation.bracket"),
            ("i", "variable"),
            ("]", "punctuation.bracket")
        ]
    );
    let group = "meta.bracket.square.access.c";
    assert_eq!(
        stacks(C, "a[i]"),
        [
            ("a", vec!["source.c", group, "variable.object.c"]),
            (
                "[",
                vec![
                    "source.c",
                    group,
                    "punctuation.definition.begin.bracket.square.c"
                ]
            ),
            ("i", vec!["source.c", group]),
            (
                "]",
                vec![
                    "source.c",
                    group,
                    "punctuation.definition.end.bracket.square.c"
                ]
            ),
        ]
    );
}

#[test]
fn trailing_return_types_preserve_qualifiers_without_changing_pointer_access() {
    let source = "auto label() -> app::text::view; void reset(Cell *p) { p->view = 0; }";
    let names = captures(Cpp, source);
    assert!(names.contains(&("view", "type")));
    assert!(names.contains(&("view", "property")));
    let tokens = stacks(Cpp, source);
    for (word, suffix) in [
        (
            "->",
            &["punctuation.definition.function.return-type.cpp"][..],
        ),
        (
            "app",
            &[
                "meta.qualified-type.cpp",
                "entity.name.scope-resolution.cpp",
            ],
        ),
        ("view", &["meta.qualified-type.cpp", "entity.name.type.cpp"]),
    ] {
        assert!(
            tokens
                .iter()
                .any(|(name, scopes)| *name == word && scopes.ends_with(suffix)),
            "{word}"
        );
    }
    check_prefixes(Cpp, source);
}

#[test]
fn in_class_constructors_bind_parameters_but_member_initializers_read_them() {
    let src =
        "class Page final { public: explicit Page(int width) : width_(width) {} int width_; };";
    let tm = stacks(Cpp, src);
    assert!(tm.iter().any(|(name, path)| *name == "Page"
        && path.ends_with(&[
            "entity.name.function.constructor.cpp",
            "entity.name.function.definition.special.constructor.cpp"
        ])));
    assert_eq!(
        tm.iter()
            .filter(
                |(name, path)| *name == "width" && path.last() == Some(&"variable.parameter.cpp")
            )
            .count(),
        1
    );
    assert!(
        tm.iter().any(|(name, path)| *name == "width_"
            && path.last() == Some(&"entity.name.function.call.cpp"))
    );
    check_prefixes(Cpp, src);
}

#[test]
fn type_positions_distinguish_protocols_template_arguments_and_c_aliases() {
    let src = "@interface Note : NSObject <NSCopying, NSCoding>\n@end";
    let tm = stacks(ObjectiveC, src);
    for name in ["NSCopying", "NSCoding"] {
        assert!(captures(ObjectiveC, src).contains(&(name, "type")));
        assert!(tm.iter().any(|(word, scopes)| *word == name
            && scopes.ends_with(&["meta.protocol-list.objc", "support.other.protocol.objc"])));
    }
    check_prefixes(ObjectiveC, src);
    let template = "std::vector<std::string> names; int x = p->string;";
    assert!(captures(Cpp, template).contains(&("string", "type")));
    assert!(captures(Cpp, template).contains(&("string", "property")));
    let tm = stacks(
        C,
        "typedef struct record record_t; void read(record_t *r) { r->record_t = 0; }",
    );
    assert_eq!(
        tm.iter()
            .filter(|(word, path)| *word == "record_t"
                && path.last() == Some(&"support.type.posix-reserved.c"))
            .count(),
        2
    );
}
