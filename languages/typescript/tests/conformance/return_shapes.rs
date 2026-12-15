use lumink_core::{Mode, tokenize};
use lumink_language_typescript::TypeScript;

fn member_at(source: &str, marker: &str, name: &str) -> Option<(&'static str, u32)> {
    let start = source.find(marker).unwrap() + marker.rfind(name).unwrap();
    let start = u32::try_from(start).unwrap();
    let end = start + u32::try_from(name.len()).unwrap();
    let doc = tokenize(&mut TypeScript::default(), source, Mode::Combined).unwrap();
    doc.semantic_tokens()
        .iter()
        .find(|token| token.range == (start..end).into())
        .map(|token| {
            (
                doc.metadata().legend.token_types[token.kind.0 as usize],
                token.modifiers,
            )
        })
}

#[test]
fn resolves_shared_return_members_in_generic_destructuring() {
    let source = include_str!("../inputs/witnesses/return-shapes.ts");
    assert_eq!(
        member_at(source, "({ shared,", "shared"),
        Some(("property", 1))
    );
    assert_eq!(
        member_at(source, "shared, node }", "node"),
        Some(("property", 1))
    );
    assert_eq!(
        member_at(source, "nullable(true)?.field", "field"),
        Some(("property", 0))
    );
}

#[test]
fn requires_member_evidence_in_every_return_branch() {
    let source = r"
function pick(flag: boolean) {
    if (flag) return { shared: 1, left: 1 };
    return { shared: 2, right: 2 };
}
pick(true).shared;
pick(true).left;
pick(true).right;
function uncertain(flag: boolean) {
    if (flag) return { field: 1 };
    return missing;
}
uncertain(true).field;
function recursive(flag: boolean) {
    if (flag) return { field: 1 };
    return recursive(flag);
}
recursive(true).field;
";
    assert_eq!(
        member_at(source, "pick(true).shared", "shared"),
        Some(("property", 0))
    );
    for (marker, name) in [
        ("pick(true).left", "left"),
        ("pick(true).right", "right"),
        ("uncertain(true).field", "field"),
        ("recursive(true).field", "field"),
    ] {
        assert_eq!(member_at(source, marker, name), None, "{marker}");
    }
}

#[test]
fn isolates_nested_function_returns_and_accepts_bare_returns() {
    let source = r"
function outer(flag: boolean) {
    function inner() { return missing; }
    const arrow = () => { return { nested: 1 }; };
    if (flag) { return; }
    return { field: 1 };
}
outer(true)?.field;
outer(true)?.nested;
function withFinally() {
    try { return { left: 1 }; }
    finally { return { right: 1 }; }
}
withFinally().left;
";
    assert_eq!(
        member_at(source, "outer(true)?.field", "field"),
        Some(("property", 0))
    );
    assert_eq!(member_at(source, "outer(true)?.nested", "nested"), None);
    assert_eq!(member_at(source, "withFinally().left", "left"), None);
}

#[test]
fn unsupported_generic_arguments_do_not_replace_unknowns_with_constraints() {
    let source = r"
function wrap<T extends { run(): void }>(value: T, flag: boolean) {
    if (flag) return { item: value, field: 1 };
    return { item: value, field: 2 };
}
wrap(missing, true).field;
wrap(missing, true).item.run;
function identity<T extends { run(): void }>(value: T): T { return value; }
identity(missing).run;
function unknownResult(flag: boolean) {
    if (flag) return () => 1;
    return missing;
}
const callback = unknownResult(true);
function outer<T extends { run(): void }>(value: T, flag: boolean) {
    function inner<U>(ignored: U, flag: boolean) { return { item: value, field: 1 }; }
    return inner(missing, flag);
}
outer(missing, true).field;
outer(missing, true).item.run;
";
    assert_eq!(
        member_at(source, "wrap(missing, true).field", "field"),
        Some(("property", 0))
    );
    assert_eq!(
        member_at(source, "wrap(missing, true).item.run", "run"),
        None
    );
    assert_eq!(member_at(source, "identity(missing).run", "run"), None);
    assert_eq!(
        member_at(source, "outer(missing, true).field", "field"),
        Some(("property", 0))
    );
    assert_eq!(
        member_at(source, "outer(missing, true).item.run", "run"),
        None
    );
    assert_eq!(
        member_at(source, "const callback", "callback"),
        Some(("variable", 3))
    );
}

#[test]
fn builtin_undefined_is_nullish_and_shadowed_undefined_is_a_real_value() {
    let source = r"
const maybe = (flag: boolean) => flag ? { field: 1 } : undefined;
const block = (flag: boolean) => { return flag ? { field: 1 } : undef\u0069ned; };
maybe(true)?.field;
block(true)?.field;
function shadow(flag: boolean, undefined: { other: number }) {
    const pick = () => flag ? { field: 1 } : undefined;
    pick().field;
}
function opaque(flag: boolean, undefined: any) {
    const pick = () => flag ? { field: 1 } : undefined;
    pick().field;
}
";
    assert_eq!(
        member_at(source, "maybe(true)?.field", "field"),
        Some(("property", 0))
    );
    assert_eq!(
        member_at(source, "block(true)?.field", "field"),
        Some(("property", 0))
    );
    assert_eq!(member_at(source, "pick().field", "field"), None);
    let opaque = &source[source.find("function opaque").unwrap()..];
    assert_eq!(member_at(opaque, "pick().field", "field"), None);
}
