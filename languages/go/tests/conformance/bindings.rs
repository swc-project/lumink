//! Name resolution and semantic classification after parsing.

use lumink_core::{Language, Mode, TokenizedDocument, tokenize};
use lumink_language_go::Go;
use lumink_parser_go::span_text;

fn classification(doc: &TokenizedDocument<'_>, pos: usize) -> (&'static str, Vec<&'static str>) {
    let legend = &doc.metadata().legend;
    let token = doc
        .semantic_tokens()
        .iter()
        .find(|t| t.range.start == pos as u32)
        .unwrap();
    let modifiers = legend
        .token_modifiers
        .iter()
        .enumerate()
        .filter_map(|(i, &name)| (token.modifiers & (1 << i) != 0).then_some(name))
        .collect::<Vec<_>>();
    (legend.token_types[token.kind.0 as usize], modifiers)
}

#[test]
fn bindings_disambiguate_indices_and_resolve_shadowed_names() {
    let source = r#"package scope
func use(xs []int, i int) {
    value := Identity[int](xs[i])
    { value := "shadow"; println(value) }
    println(value)
    _ = [...]Point{{}}
}
func Identity[T any](v T) T { return v }
"#;
    let doc = tokenize(&mut Go, source, Mode::Combined).unwrap();
    let at = |pos| classification(&doc, pos);
    assert_eq!(
        at(source.find("i]").unwrap()),
        ("parameter", vec!["number"])
    );
    assert_eq!(
        at(source.find("Identity").unwrap()),
        ("function", vec!["signature"])
    );
    assert_eq!(
        at(source.find("value)").unwrap()),
        ("variable", vec!["string"])
    );
    assert_eq!(
        at(source.rfind("value)").unwrap()),
        ("variable", vec!["number"])
    );
    assert_eq!(at(source.find("...").unwrap()), ("operator", vec![]));
    assert_eq!(at(source.find("Point").unwrap()), ("type", vec![]));
}

#[test]
fn body_bindings_follow_their_signature_across_prototypes_and_closures() {
    let source = r#"package p
type Box[T any] struct{}
func external(x bool)
func (b Box[T]) apply(x int, 值 T) (result int) {
    x, y := x, 值
    func(x string) { _, _, _ = x, y, b }("")
    var z T
    _ = z
    result = x
    return
}
func other(x string) string { return x }
"#;
    let doc = tokenize(&mut Go, source, Mode::Combined).unwrap();
    let at = |suffix: &str| classification(&doc, source.find(suffix).unwrap());
    assert_eq!(at("x, y :="), ("parameter", vec!["number"]));
    assert_eq!(at("值\n"), ("parameter", vec![]));
    assert_eq!(at("x, y, b"), ("parameter", vec!["string"]));
    assert_eq!(at("b }"), ("parameter", vec!["struct"]));
    assert_eq!(at("T\n"), ("typeParameter", vec![]));
    assert_eq!(at("result ="), ("variable", vec!["number"]));
    assert_eq!(at("x\n    return"), ("parameter", vec!["number"]));
    assert_eq!(at("x }"), ("parameter", vec!["string"]));
}

#[test]
fn qualified_types_embedded_fields_and_generic_substitution() {
    // Type is declared in another file in this package. No local binding
    // information is available for either argument of the instantiated Seq2.
    let source = r#"package 示例
import ("iter"; "time")
type Pair[A, B any] struct { Left A; Right B }
type Record struct { *time.Time }
func read(local *Pair[int, string]) (int, string) {
    return local.Left, local.Right
}
func seq() iter.Seq2[Type, Type] { return nil }
func now() time.Time { return time.Time{} }
"#;
    let syntax = tokenize(&mut Go, source, Mode::SyntaxOnly).unwrap();
    assert!(syntax.semantic_tokens().is_empty());
    let doc = tokenize(&mut Go, source, Mode::Combined).unwrap();
    assert_eq!(
        doc.semantic_tokens(),
        Go.collect_semantic_tokens(source).unwrap()
    );
    let legend = &doc.metadata().legend;
    for (suffix, name, kind, modifiers) in [
        ("iter.Seq2", "iter", "namespace", &[][..]),
        ("Seq2[", "Seq2", "type", &[]),
        ("Type,", "Type", "type", &[]),
        ("Type]", "Type", "type", &[]),
        ("time.Time }", "time", "namespace", &[]),
        ("Time }", "Time", "property", &["definition", "pointer"]),
        ("Time {", "Time", "type", &[]),
        ("time.Time{}", "time", "namespace", &[]),
        ("Time{}", "Time", "type", &[]),
        ("Left,", "Left", "property", &["number"]),
        ("Right\n", "Right", "property", &["string"]),
    ] {
        let start = source.find(suffix).unwrap() as u32;
        let token = doc
            .semantic_tokens()
            .iter()
            .find(|t| t.range.start == start)
            .unwrap();
        assert_eq!(span_text(source, token.range), name);
        assert_eq!(legend.token_types[token.kind.0 as usize], kind, "{suffix}");
        let flags = legend
            .token_modifiers
            .iter()
            .enumerate()
            .filter_map(|(i, &flag)| (token.modifiers & (1 << i) != 0).then_some(flag))
            .collect::<Vec<_>>();
        assert_eq!(flags, modifiers, "{suffix}");
    }
}

#[test]
fn a_called_literal_returning_an_instance_stays_inside_its_block() {
    let source = r#"package p
type Box[T any] struct{ V T }
func f[T any](v T) {
    func(x T) Box[T] { return Box[T]{V: x} }(v)
}"#;
    let doc = tokenize(&mut Go, source, Mode::Combined).unwrap();
    let arg = doc
        .semantic_tokens()
        .iter()
        .find(|t| t.range.start as usize == source.rfind("v)").unwrap())
        .unwrap();
    assert_eq!(
        doc.metadata().legend.token_types[arg.kind.0 as usize],
        "parameter"
    );
}

#[test]
fn indexing_and_ranging_over_named_and_instantiated_values() {
    let source = r#"package p
type Names []string
type Table[T any] map[int]T
func read(names Names, values Table[int], i int) (string, int) {
    first := names[i]
    val := values[i]
    octet := first[0]
    ptr := &[1]bool{true}
    flag := ptr[0]
    for key, item := range values {
        println(key, item, octet, flag)
    }
    return first, val
}"#;
    let doc = tokenize(&mut Go, source, Mode::Combined).unwrap();
    let legend = &doc.metadata().legend;
    for (name, expected) in [
        ("first", "string"),
        ("val", "number"),
        ("key", "number"),
        ("item", "number"),
        ("octet", "number"),
        ("flag", "bool"),
    ] {
        let result = source.rfind(name).unwrap() as u32;
        let token = doc
            .semantic_tokens()
            .iter()
            .find(|t| t.range.start == result)
            .unwrap();
        let flag = legend
            .token_modifiers
            .iter()
            .position(|&m| m == expected)
            .unwrap();
        assert_eq!(token.modifiers, 1 << flag, "{name}");
    }
}

#[test]
fn predeclared_pointer_conversions_respect_aliases_and_shadowing() {
    let source = r#"package p
import mem "unsafe"
func convert(x *int) mem.Pointer { return mem.Pointer(x) }
type Record struct { Pointer int }
func read(mem Record) int { return mem.Pointer }
"#;
    let doc = tokenize(&mut Go, source, Mode::Combined).unwrap();
    let legend = &doc.metadata().legend;
    for (suffix, kind, modifier) in [
        ("mem.Pointer(", "namespace", None),
        ("Pointer(", "type", Some("pointer")),
        ("mem.Pointer }", "parameter", Some("struct")),
        ("Pointer }", "property", Some("number")),
    ] {
        let start = source.find(suffix).unwrap() as u32;
        let token = doc
            .semantic_tokens()
            .iter()
            .find(|t| t.range.start == start)
            .unwrap();
        assert_eq!(legend.token_types[token.kind.0 as usize], kind, "{suffix}");
        if let Some(modifier) = modifier {
            let bit = legend
                .token_modifiers
                .iter()
                .position(|&m| m == modifier)
                .unwrap();
            assert_ne!(token.modifiers & (1 << bit), 0, "{suffix}");
        }
    }
}

#[test]
fn builtin_map_keys_replace_the_structural_property_overlay() {
    let source = "package 示例\nvar values = map[bool]int{true: 4, false: 0}";
    let doc = tokenize(&mut Go, source, Mode::Combined).unwrap();
    let keys: Vec<_> = doc
        .captures()
        .unwrap()
        .iter()
        .filter_map(|capture| {
            let key = span_text(source, capture.range);
            matches!(key, "true" | "false")
                .then_some((key, doc.metadata().capture_names[capture.kind.0 as usize]))
        })
        .collect();
    assert_eq!(keys, [("true", "boolean"), ("false", "boolean")]);
    assert_eq!(
        doc.semantic_tokens(),
        Go.collect_semantic_tokens(source).unwrap()
    );
}

#[test]
fn type_switch_narrows_a_shadowed_nil_but_keeps_the_interface_for_predeclared_nil() {
    let source = r#"package p
func f(x any) {
    switch v := x.(type) { case (nil): println(v) }
    type nil string
    switch v := x.(type) { case nil: println(v) }
}"#;
    let doc = tokenize(&mut Go, source, Mode::Combined).unwrap();
    let modifiers = &doc.metadata().legend.token_modifiers;
    for (offset, kind) in [
        (source.find("v)").unwrap(), "interface"),
        (source.rfind("v)").unwrap(), "string"),
    ] {
        let token = doc
            .semantic_tokens()
            .iter()
            .find(|t| t.range.start as usize == offset)
            .unwrap();
        let bit = modifiers.iter().position(|&name| name == kind).unwrap();
        assert_ne!(token.modifiers & (1 << bit), 0, "{kind}");
    }
}

#[test]
fn comma_ok_results_follow_the_rhs_through_parentheses_and_var_declarations() {
    let source = r#"package p
var table map[int]string
var _, okMap = (table[0])
func check(ch <-chan int, x any) {
    var _, okChan = (<-ch)
    _, okType := (x.(string))
    _, okIndex := (table[1])
    println(okMap, okChan, okType, okIndex)
}"#;
    let doc = tokenize(&mut Go, source, Mode::Combined).unwrap();
    let modifiers = &doc.metadata().legend.token_modifiers;
    let flag = 1 << modifiers.iter().position(|&name| name == "bool").unwrap();
    for (offset, _) in source.match_indices("ok") {
        let token = doc
            .semantic_tokens()
            .iter()
            .find(|t| t.range.start as usize == offset)
            .unwrap();
        assert_ne!(
            token.modifiers & flag,
            0,
            "{}",
            span_text(source, token.range)
        );
    }
}
