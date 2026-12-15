use lumink_core::{ByteRange, Mode, tokenize};
use lumink_language_typescript::TypeScript;

type ExpectedSite<'a> = (&'a str, &'a str, Option<(&'a str, &'a [&'a str])>);

fn check(language: &mut TypeScript, source: &str, expected: &[ExpectedSite<'_>]) {
    let document = tokenize(language, source, Mode::Combined).unwrap();
    let legend = &document.metadata().legend;
    for &(marker, name, expected) in expected {
        let start = source.find(marker).unwrap() + marker.rfind(name).unwrap();
        let range = ByteRange {
            start: u32::try_from(start).unwrap(),
            end: u32::try_from(start + name.len()).unwrap(),
        };
        let actual = document
            .semantic_tokens()
            .iter()
            .find(|token| token.range == range)
            .map(|token| (legend.token_types[token.kind.0 as usize], token.modifiers));
        let expected = expected.map(|(kind, modifiers)| {
            (
                kind,
                modifiers.iter().fold(0, |bits, name| {
                    bits | (1
                        << legend
                            .token_modifiers
                            .iter()
                            .position(|candidate| candidate == name)
                            .unwrap())
                }),
            )
        });
        assert_eq!(actual, expected, "{marker}");
    }
}

#[test]
fn resolves_primitive_members_library_objects_and_value_alternatives() {
    check(
        &mut TypeScript::default(),
        include_str!("../inputs/upstream/library-foundations.ts"),
        &[
            ("Math.min", "min", Some(("method", &["defaultLibrary"]))),
            ("Math.max", "max", Some(("method", &["defaultLibrary"]))),
            ("Math.floor", "floor", Some(("method", &["defaultLibrary"]))),
            ("Math.abs", "abs", Some(("method", &["defaultLibrary"]))),
            (
                "JSON.stringify({})",
                "stringify",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "JSON.stringify({}).toLowerCase",
                "toLowerCase",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "Number.isFinite",
                "isFinite",
                Some(("method", &["defaultLibrary"])),
            ),
            ("Symbol.for", "for", Some(("method", &["defaultLibrary"]))),
            (
                "Symbol.keyFor",
                "keyFor",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "keyFor(Symbol()).slice",
                "slice",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "\nisFinite(1)",
                "isFinite",
                Some(("function", &["defaultLibrary"])),
            ),
            (
                "\nisNaN(1)",
                "isNaN",
                Some(("function", &["defaultLibrary"])),
            ),
            (
                "text.substring",
                "substring",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "substring(1).toUpperCase",
                "toUpperCase",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "\"literal\".charAt",
                "charAt",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "charAt(0).toLowerCase",
                "toLowerCase",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "${text}`.charCodeAt",
                "charCodeAt",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "quoted.startsWith",
                "startsWith",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "pattern.test",
                "test",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "pattern.exec",
                "exec",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "(values = [])).push",
                "push",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "(values ?? []).slice",
                "slice",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "(values ??= []).forEach",
                "forEach",
                Some(("method", &["defaultLibrary"])),
            ),
            ("[].concat", "concat", Some(("method", &["defaultLibrary"]))),
            ("  Math.max", "max", Some(("property", &[]))),
            ("  JSON.stringify", "stringify", Some(("property", &[]))),
            ("(opaque ?? []).push", "push", None),
        ],
    );
}

#[test]
fn apparent_primitive_types_keep_the_no_library_boundary() {
    check(
        &mut TypeScript::without_builtins(),
        include_str!("../inputs/upstream/library-foundations.ts"),
        &[
            ("Math.min", "min", None),
            ("JSON.stringify({})", "stringify", None),
            ("text.substring", "substring", None),
            ("pattern.test", "test", None),
            ("(values = [])).push", "push", None),
            ("  Math.max", "max", Some(("property", &[]))),
        ],
    );
}

#[test]
fn supplies_modifiers_for_semantic_style_witnesses() {
    check(
        &mut TypeScript::default(),
        include_str!("../inputs/witnesses/semantic-styles.ts"),
        &[
            (
                "Array.isArray",
                "isArray",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "BigInt(1)",
                "BigInt",
                Some(("function", &["defaultLibrary"])),
            ),
            ("class Box", "Box", Some(("class", &["declaration"]))),
            ("new Box", "Box", Some(("class", &[]))),
            ("local.isArray", "isArray", Some(("method", &[]))),
            ("convert(1)", "convert", Some(("function", &[]))),
            ("  Array.isArray", "isArray", Some(("method", &[]))),
            ("return BigInt", "BigInt", Some(("function", &[]))),
        ],
    );
}

#[test]
fn resolves_globals_and_members_through_aliases_and_constructor_results() {
    check(
        &mut TypeScript::default(),
        r"
Object; Array; type O = Object; type A = Array<() => void>;
const Constructor = Array; Constructor.isArray;
const getKeys = Object.keys; getKeys;
Object.prototype.toString;
const instance = new Object(); instance.hasOwnProperty;
const values = Array.of(1); values.forEach;
const array = new Array(); array.forEach;
",
        &[
            ("Object;", "Object", Some(("class", &["defaultLibrary"]))),
            ("Array;", "Array", Some(("class", &["defaultLibrary"]))),
            (
                "O = Object",
                "Object",
                Some(("interface", &["defaultLibrary"])),
            ),
            (
                "A = Array",
                "Array",
                Some(("interface", &["defaultLibrary"])),
            ),
            (
                "const Constructor",
                "Constructor",
                Some(("class", &["declaration"])),
            ),
            ("Constructor.isArray", "Constructor", Some(("class", &[]))),
            (
                "Constructor.isArray",
                "isArray",
                Some(("method", &["defaultLibrary"])),
            ),
            ("getKeys;", "getKeys", Some(("function", &["readonly"]))),
            ("Object.keys", "keys", Some(("method", &["defaultLibrary"]))),
            (
                "Object.prototype",
                "prototype",
                Some(("property", &["readonly", "defaultLibrary"])),
            ),
            (
                "prototype.toString",
                "toString",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "instance.hasOwnProperty",
                "hasOwnProperty",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "values.forEach",
                "forEach",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "array.forEach",
                "forEach",
                Some(("method", &["defaultLibrary"])),
            ),
        ],
    );
}

#[test]
fn shares_array_element_projections_with_generic_library_types() {
    check(
        &mut TypeScript::default(),
        r"
type Callbacks<T> = ReadonlyArray<T>;
declare const callbacks: Callbacks<() => void>;
callbacks.forEach(callback => callback());
for (const callback of callbacks) callback();
const first = callbacks[0]; first();
declare const objects: Array<{ run(): void }>;
objects.forEach(({ run }) => run());
",
        &[
            (
                "callbacks.forEach",
                "forEach",
                Some(("method", &["defaultLibrary"])),
            ),
            ("callback());", "callback", Some(("function", &[]))),
            (
                "callbacks) callback();",
                "callback",
                Some(("function", &["readonly"])),
            ),
            ("first();", "first", Some(("function", &["readonly"]))),
            ("run());", "run", Some(("function", &[]))),
        ],
    );
}

#[test]
fn retains_readonly_array_and_tuple_contracts() {
    check(
        &mut TypeScript::default(),
        r"
declare const mutable: Array<number>;
declare const named: ReadonlyArray<number>;
declare const syntax: readonly number[];
declare const tuple: readonly [number];
mutable.length; mutable.push;
named.length; named.push; named.toSorted;
syntax.length; syntax.push; syntax.forEach;
tuple.length; tuple.push;
ReadonlyArray;
",
        &[
            (
                "mutable.length",
                "length",
                Some(("property", &["defaultLibrary"])),
            ),
            (
                "mutable.push",
                "push",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "named.length",
                "length",
                Some(("property", &["readonly", "defaultLibrary"])),
            ),
            ("named.push", "push", None),
            (
                "named.toSorted",
                "toSorted",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "syntax.length",
                "length",
                Some(("property", &["readonly", "defaultLibrary"])),
            ),
            ("syntax.push", "push", None),
            (
                "syntax.forEach",
                "forEach",
                Some(("method", &["defaultLibrary"])),
            ),
            ("tuple.length", "length", None),
            ("tuple.push", "push", None),
            ("ReadonlyArray;", "ReadonlyArray", None),
        ],
    );
}

#[test]
fn local_bindings_and_opaque_imports_block_builtin_identity() {
    check(
        &mut TypeScript::default(),
        r"
import { Array } from './external';
import type { Object } from './external';
Array.isArray; type External = Object;
function local(Object: { keys: number }) { Object.keys; }
declare const custom: { forEach(callback: (item: unknown) => void): void };
custom.forEach(item => item());
declare const receiver: { Array: { from: number } };
receiver.Array.from;
",
        &[
            ("Array.", "Array", None),
            ("Array.isArray", "isArray", None),
            ("External = Object", "Object", None),
            ("{ Object.keys", "Object", Some(("parameter", &[]))),
            ("Object.keys", "keys", Some(("property", &[]))),
            ("item());", "item", Some(("parameter", &[]))),
            ("receiver.Array", "Array", Some(("property", &[]))),
            ("Array.from", "from", Some(("property", &[]))),
        ],
    );
}

#[test]
fn respects_independent_type_and_value_namespaces() {
    check(
        &mut TypeScript::default(),
        r"
type Array<T> = { local(): T };
Array.isArray;
declare const data: Array<number>; data.local; data.forEach;
const Object = () => 0;
Object(); type Instance = Object;
declare const value: Instance; value.toString;
",
        &[
            ("Array.", "Array", Some(("class", &["defaultLibrary"]))),
            (
                "Array.isArray",
                "isArray",
                Some(("method", &["defaultLibrary"])),
            ),
            ("data: Array", "Array", Some(("type", &[]))),
            ("data.local", "local", Some(("method", &[]))),
            ("data.forEach", "forEach", None),
            ("Object();", "Object", Some(("function", &["readonly"]))),
            (
                "Instance = Object",
                "Object",
                Some(("interface", &["defaultLibrary"])),
            ),
            (
                "value.toString",
                "toString",
                Some(("method", &["defaultLibrary"])),
            ),
        ],
    );
}

#[test]
fn no_library_mode_keeps_language_intrinsics_and_local_facts() {
    check(
        &mut TypeScript::without_builtins(),
        r"
Object.keys; Array.isArray;
declare const list: (() => void)[];
list.forEach(item => item());
const first = list[0]; first();
const absent = undefined;
",
        &[
            ("Object.keys", "Object", None),
            ("Object.keys", "keys", None),
            ("Array.", "Array", None),
            ("Array.isArray", "isArray", None),
            ("list.forEach", "forEach", None),
            ("item());", "item", Some(("parameter", &[]))),
            ("first();", "first", Some(("function", &["readonly"]))),
            ("undefined;", "undefined", None),
        ],
    );
}

#[test]
fn keeps_deep_named_array_elements_lazy() {
    let depth = 1_024;
    let source = format!(
        "declare const nested: {}() => void{}; nested.forEach;",
        "Array<".repeat(depth),
        ">".repeat(depth),
    );
    check(
        &mut TypeScript::default(),
        &source,
        &[
            (
                "nested.forEach",
                "nested",
                Some(("variable", &["readonly"])),
            ),
            (
                "nested.forEach",
                "forEach",
                Some(("method", &["defaultLibrary"])),
            ),
        ],
    );
}

#[test]
fn distinguishes_library_type_value_and_namespace_meanings() {
    check(
        &mut TypeScript::default(),
        r"
type Index = Map<string, number>;
type Unique = Set<string>;
type Future = Promise<void>;
type ReadIndex = ReadonlyMap<string, number>;
type Items = Iterable<number>;
type Cursor = IterableIterator<number>;
type Descriptor = TypedPropertyDescriptor<number>;
type Pattern = globalThis.RegExp;
declare const qualified: globalThis.Map<object, () => void>;
const fromQualified = qualified.get({}); fromQualified;
Map; Set; Promise; Error; RegExp; Number; String;
Reflect.ownKeys({});
globalThis.Number; globalThis.String(1);
globalThis.BigInt(1); globalThis.Symbol;
",
        &[
            (
                "Index = Map",
                "Map",
                Some(("interface", &["defaultLibrary"])),
            ),
            (
                "Unique = Set",
                "Set",
                Some(("interface", &["defaultLibrary"])),
            ),
            (
                "Future = Promise",
                "Promise",
                Some(("interface", &["defaultLibrary"])),
            ),
            (
                "ReadIndex = ReadonlyMap",
                "ReadonlyMap",
                Some(("interface", &["defaultLibrary"])),
            ),
            (
                "Items = Iterable",
                "Iterable",
                Some(("interface", &["defaultLibrary"])),
            ),
            (
                "Cursor = IterableIterator",
                "IterableIterator",
                Some(("interface", &["defaultLibrary"])),
            ),
            (
                "Descriptor = TypedPropertyDescriptor",
                "TypedPropertyDescriptor",
                Some(("interface", &["defaultLibrary"])),
            ),
            (
                "Pattern = globalThis.RegExp",
                "RegExp",
                Some(("interface", &["defaultLibrary"])),
            ),
            (
                "fromQualified;",
                "fromQualified",
                Some(("function", &["readonly"])),
            ),
            ("Map;", "Map", Some(("class", &["defaultLibrary"]))),
            ("Set;", "Set", Some(("class", &["defaultLibrary"]))),
            ("Promise;", "Promise", Some(("class", &["defaultLibrary"]))),
            ("Error;", "Error", Some(("class", &["defaultLibrary"]))),
            (
                "Error; RegExp",
                "RegExp",
                Some(("class", &["defaultLibrary"])),
            ),
            (
                "Reflect.ownKeys",
                "Reflect",
                Some(("namespace", &["defaultLibrary"])),
            ),
            (
                "Reflect.ownKeys",
                "ownKeys",
                Some(("function", &["defaultLibrary"])),
            ),
            ("globalThis.Number", "globalThis", None),
            (
                "globalThis.Number",
                "Number",
                Some(("class", &["defaultLibrary"])),
            ),
            (
                "globalThis.String",
                "String",
                Some(("class", &["defaultLibrary"])),
            ),
            (
                "globalThis.BigInt",
                "BigInt",
                Some(("function", &["defaultLibrary"])),
            ),
            (
                "globalThis.Symbol",
                "Symbol",
                Some(("variable", &["defaultLibrary"])),
            ),
        ],
    );
}

#[test]
fn projects_generic_library_member_results_by_receiver_instance() {
    check(
        &mut TypeScript::default(),
        r"
type Callback = () => void;
const callbacks = new WeakMap<object, Callback>();
const numbers = new WeakMap<object, number>();
const fnValue = callbacks.get({}); fnValue;
const numValue = numbers.get({}); numValue;
const Ctor = WeakMap;
const aliased = new Ctor<object, Callback>();
const aliasValue = aliased.get({}); aliasValue;
class Wrapper<T> { create() { return new WeakMap<object, T>(); } }
declare const wrapper: Wrapper<Callback>;
const wrapped = wrapper.create().get({}); wrapped;
declare const annotated: ReadonlyMap<object, Callback>;
const readValue = annotated.get({}); readValue;
annotated.set;
const sequence = new Array<Callback>();
sequence.forEach(item => item());
",
        &[
            (
                "callbacks.get",
                "get",
                Some(("method", &["defaultLibrary"])),
            ),
            ("fnValue;", "fnValue", Some(("function", &["readonly"]))),
            ("numValue;", "numValue", Some(("variable", &["readonly"]))),
            (
                "aliasValue;",
                "aliasValue",
                Some(("function", &["readonly"])),
            ),
            ("wrapped;", "wrapped", Some(("function", &["readonly"]))),
            ("readValue;", "readValue", Some(("function", &["readonly"]))),
            ("annotated.set", "set", None),
            ("item());", "item", Some(("function", &[]))),
        ],
    );
}

#[test]
fn projects_return_type_without_treating_an_overload_set_as_a_union() {
    check(
        &mut TypeScript::default(),
        r"
type Callback = () => void;
interface Factory { (): number; (): Callback; }
declare const factory: Factory;
let projected: ReturnType<typeof factory>; projected;
interface Reversed { (): Callback; (): number; }
declare const reversed: Reversed;
let numeric: ReturnType<typeof reversed>; numeric;
type NamedFactory = (() => Callback) & { name: string };
let named: ReturnType<NamedFactory>; named;
let overload: ReturnType<(() => Callback) & (() => number)>; overload;
let union: ReturnType<(() => Callback) | (() => number)>; union;
let functions: ReturnType<(() => Callback) | (() => (() => number))>; functions;
class Holder {
    factory(): Callback { return () => {}; }
    run() { let local: ReturnType<typeof this.factory>; local; }
}
",
        &[
            (
                "projected: ReturnType",
                "ReturnType",
                Some(("type", &["defaultLibrary"])),
            ),
            ("projected;", "projected", Some(("function", &[]))),
            ("numeric;", "numeric", Some(("variable", &[]))),
            ("named;", "named", Some(("function", &[]))),
            ("overload;", "overload", Some(("variable", &[]))),
            ("union;", "union", Some(("variable", &[]))),
            ("functions;", "functions", Some(("function", &[]))),
            ("local;", "local", Some(("function", &["local"]))),
        ],
    );
}

#[test]
fn builtin_operators_and_global_objects_respect_local_and_imported_names() {
    check(
        &mut TypeScript::default(),
        r"
import { WeakMap } from './external';
const cache = new WeakMap<object, () => void>();
const unknown = cache.get({}); unknown;
type ReturnType<T> = number;
declare const factory: () => () => void;
let local: ReturnType<typeof factory>; local;
function scoped(globalThis: { Number: number }, Reflect: { ownKeys: number }) {
    globalThis.Number; Reflect.ownKeys;
}
const Number = 1; Number;
globalThis.Number;
",
        &[
            ("unknown;", "unknown", Some(("variable", &["readonly"]))),
            ("local: ReturnType", "ReturnType", Some(("type", &[]))),
            ("local;", "local", Some(("variable", &[]))),
            (
                "{\n    globalThis.Number",
                "Number",
                Some(("property", &[])),
            ),
            ("Reflect.ownKeys", "ownKeys", Some(("property", &[]))),
            (
                "Number;\nglobalThis",
                "Number",
                Some(("variable", &["readonly"])),
            ),
            (
                "globalThis.Number;\n",
                "Number",
                Some(("class", &["defaultLibrary"])),
            ),
        ],
    );
}

#[test]
fn nested_builtin_return_projections_do_not_recurse_on_the_rust_stack() {
    let depth = 1_024;
    let source = format!(
        "let value: {}() => void{}; value;",
        "ReturnType<".repeat(depth),
        ">".repeat(depth),
    );
    check(
        &mut TypeScript::default(),
        &source,
        &[("value;", "value", Some(("variable", &[])))],
    );
}

#[test]
fn qualified_library_types_respect_namespace_shadowing() {
    check(
        &mut TypeScript::default(),
        r"
namespace globalThis { export type RegExp = () => void; }
let pattern: globalThis.RegExp; pattern;
",
        &[
            ("pattern: globalThis.RegExp", "RegExp", Some(("type", &[]))),
            ("pattern;", "pattern", Some(("function", &[]))),
        ],
    );
}

#[test]
fn distributes_library_construction_and_calls_over_known_branches() {
    check(
        &mut TypeScript::default(),
        r"
declare const flag: boolean;
const Constructor = flag ? Array : Array;
const constructed = new Constructor<() => void>();
constructed.forEach(item => item());
const called = Constructor();
called.forEach;
",
        &[
            ("item());", "item", Some(("function", &[]))),
            (
                "called.forEach",
                "forEach",
                Some(("method", &["defaultLibrary"])),
            ),
        ],
    );
}

#[test]
fn propagates_sequence_elements_results_and_callback_parameters() {
    check(
        &mut TypeScript::default(),
        include_str!("../inputs/upstream/library-sequences.ts"),
        &[
            (
                "word.toUpperCase",
                "toUpperCase",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "all.indexOf",
                "indexOf",
                Some(("method", &["defaultLibrary"])),
            ),
            (").join", "join", Some(("method", &["defaultLibrary"]))),
            (
                "nested[0].filter",
                "filter",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "word.startsWith",
                "startsWith",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "nested.every",
                "every",
                Some(("method", &["defaultLibrary"])),
            ),
            ("group.some", "some", Some(("method", &["defaultLibrary"]))),
            (
                "word.endsWith",
                "endsWith",
                Some(("method", &["defaultLibrary"])),
            ),
            ("word.slice", "slice", Some(("method", &["defaultLibrary"]))),
            (
                "nested[index][index].toLowerCase",
                "toLowerCase",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "nested[nested.length - 1][0].charAt",
                "charAt",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "words.slice().sort",
                "sort",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "word.substring",
                "substring",
                Some(("method", &["defaultLibrary"])),
            ),
        ],
    );
}

#[test]
fn resolves_library_bases_iterators_and_collection_callback_slots() {
    check(
        &mut TypeScript::default(),
        include_str!("../inputs/upstream/library-sequences.ts"),
        &[
            (
                "inherited.get",
                "get",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "inherited.get(\"a\")?.has",
                "has",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "inherited.forEach",
                "forEach",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "collections[index].set",
                "set",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "collections[collections.length - 1].clear",
                "clear",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "map.forEach",
                "forEach",
                Some(("method", &["defaultLibrary"])),
            ),
            ("values.add", "add", Some(("method", &["defaultLibrary"]))),
            (
                "key.toUpperCase",
                "toUpperCase",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "source.delete",
                "delete",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "map.values",
                "values",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "of map.values()) values.has",
                "has",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "map.entries().next",
                "next",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "key.toLowerCase",
                "toLowerCase",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "iterator.next().value?.has",
                "has",
                Some(("method", &["defaultLibrary"])),
            ),
        ],
    );
}

#[test]
fn preserves_branch_and_finite_key_facts_through_projected_values() {
    check(
        &mut TypeScript::default(),
        include_str!("../inputs/upstream/library-sequences.ts"),
        &[
            (
                "input.values.map",
                "map",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "nested[0].forEach",
                "forEach",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "value.toUpperCase());\n      break",
                "toUpperCase",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "(buckets[keyName] ??= []).push",
                "push",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "(buckets?.[keyName] ?? fallback).map",
                "map",
                Some(("method", &["defaultLibrary"])),
            ),
            (
                "value => value).filter",
                "filter",
                Some(("method", &["defaultLibrary"])),
            ),
        ],
    );
}

#[test]
fn rejects_unproven_library_context_and_out_of_domain_keys() {
    let source = include_str!("../inputs/upstream/library-sequences.ts");
    check(
        &mut TypeScript::default(),
        source,
        &[
            ("opaque.map(value => value.toUpperCase", "toUpperCase", None),
            (
                "custom.map(() => \"a\").filter",
                "filter",
                Some(("property", &[])),
            ),
            ("collections[unknownIndex].clear", "clear", None),
            ("mixed.map", "map", Some(("method", &[]))),
            ("mixed.map(value => value.toUpperCase", "toUpperCase", None),
            ("buckets?.[wrongKey]?.push", "push", None),
        ],
    );
    check(
        &mut TypeScript::without_builtins(),
        source,
        &[
            ("word.toUpperCase", "toUpperCase", None),
            ("inherited.get", "get", None),
            ("map.entries().next", "next", None),
            ("input.values.map", "map", None),
            ("(buckets?.[keyName] ?? fallback).map", "map", None),
        ],
    );
}

#[test]
fn explicit_library_result_arguments_precede_callback_inference() {
    check(
        &mut TypeScript::default(),
        r#"
        declare const words: string[];
        declare const opaque: any;
        const explicit = words.map<Set<number>>(() => opaque);
        explicit[0].has(1);
    "#,
        &[(
            "explicit[0].has",
            "has",
            Some(("method", &["defaultLibrary"])),
        )],
    );
}
