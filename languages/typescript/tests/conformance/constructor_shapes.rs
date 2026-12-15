use lumink_core::{ByteRange, Mode, tokenize};
use lumink_language_typescript::TypeScript;

fn kind_at(source: &str, marker: &str, name: &str) -> Option<(&'static str, u32)> {
    let at = source.find(marker).unwrap() + marker.rfind(name).unwrap();
    let doc = tokenize(&mut TypeScript::without_builtins(), source, Mode::Combined).unwrap();
    let range = ByteRange {
        start: u32::try_from(at).unwrap(),
        end: u32::try_from(at + name.len()).unwrap(),
    };
    doc.semantic_tokens()
        .iter()
        .find(|t| t.range == range)
        .map(|t| {
            (
                doc.metadata().legend.token_types[t.kind.0 as usize],
                t.modifiers,
            )
        })
}

#[test]
fn instantiates_local_constructors_through_direct_alias_and_namespace_references() {
    let source = include_str!("../inputs/upstream/constructor-instantiation.ts");
    for (marker, name, expected) in [
        ("const callback", "callback", ("function", 3)),
        ("callback();", "callback", ("function", 2)),
        ("get().run", "run", ("method", 0)),
        ("nested();", "nested", ("function", 2)),
    ] {
        assert_eq!(kind_at(source, marker, name), Some(expected), "{marker}");
    }
}

#[test]
fn separates_constructor_instantiations_and_preserves_outer_substitutions() {
    let source = r"
declare class Box<T> { get(): T; }
const fnBox = new Box<() => void>();
const numBox = new Box<number>();
const fnValue = fnBox.get(); fnValue();
const numValue = numBox.get(); numValue;
class Wrapper<T> { create() { return new Box<T>(); } }
declare const wrapper: Wrapper<() => void>;
const wrapped = wrapper.create().get(); wrapped();
";
    assert_eq!(
        kind_at(source, "fnValue();", "fnValue"),
        Some(("function", 2))
    );
    assert_eq!(
        kind_at(source, "numValue;", "numValue"),
        Some(("variable", 2))
    );
    assert_eq!(
        kind_at(source, "wrapped();", "wrapped"),
        Some(("function", 2))
    );
}
