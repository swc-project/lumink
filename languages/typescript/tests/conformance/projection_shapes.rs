use lumink_core::{ByteRange, Mode, tokenize};
use lumink_language_typescript::TypeScript;

type ExpectedSite<'a> = (&'a str, &'a str, Option<(&'a str, u32)>);

fn check(source: &str, expectations: &[ExpectedSite<'_>]) {
    let doc = tokenize(&mut TypeScript::default(), source, Mode::Combined).unwrap();
    for &(marker, name, expected) in expectations {
        let start = source.find(marker).unwrap() + marker.rfind(name).unwrap();
        let range = ByteRange {
            start: u32::try_from(start).unwrap(),
            end: u32::try_from(start + name.len()).unwrap(),
        };
        let actual = doc
            .semantic_tokens()
            .iter()
            .find(|token| token.range == range)
            .map(|token| {
                (
                    doc.metadata().legend.token_types[token.kind.0 as usize],
                    token.modifiers,
                )
            });
        assert_eq!(actual, expected, "{marker}");
    }
}

#[test]
fn projects_array_elements_through_iteration_indexing_and_nested_patterns() {
    check(
        r"
declare const callbacks: (() => void)[];
for (const callback of callbacks) callback();
callbacks[0]();
const first = callbacks[0]; first();
declare const entries: readonly (readonly [() => void, string])[];
for (const [getValue, key] of entries) getValue();
declare const pair: readonly [number, { execute(): void }];
const [, task] = pair; task.execute();
declare const handlers: { nested: { run(): void } }[];
for (const { nested: { run } } of handlers) run();
",
        &[
            ("callback();", "callback", Some(("function", 2))),
            ("const first", "first", Some(("function", 3))),
            ("first();", "first", Some(("function", 2))),
            ("getValue();", "getValue", Some(("function", 2))),
            ("task.execute", "execute", Some(("method", 0))),
            ("run();", "run", Some(("function", 2))),
        ],
    );
}

#[test]
fn supplies_array_callback_context_to_nested_callbacks_and_destructuring() {
    check(
        r"
declare const groups: (() => void)[][];
groups.forEach(group => group.forEach(run => run()));
declare const entries: (readonly [() => void, string])[];
entries.forEach(([read, key]) => read());
declare const records: { invoke(): void }[];
records.forEach(({ invoke }) => invoke());
",
        &[
            ("run()));", "run", Some(("function", 0))),
            ("read());", "read", Some(("function", 0))),
            ("invoke());", "invoke", Some(("function", 0))),
        ],
    );
}

#[test]
fn does_not_invent_sequence_context_for_unknown_receivers_or_other_iteration_kinds() {
    check(
        r"
declare const mixed: (() => void)[] | { forEach: any };
mixed.forEach(value => value());
declare const custom: { forEach(callback: (value: number) => void): void };
custom.forEach(item => item());
declare const callbacks: (() => void)[];
callbacks.forEach((explicit: number) => explicit());
for (const key in callbacks) key();
async function visit() { for await (const value of callbacks) value(); }
",
        &[
            ("value());", "value", Some(("parameter", 0))),
            ("item());", "item", Some(("parameter", 0))),
            ("explicit());", "explicit", Some(("parameter", 0))),
            ("key();", "key", Some(("variable", 2))),
            ("value(); }", "value", Some(("variable", 34))),
        ],
    );
}

#[test]
fn projects_mapped_keys_values_and_readonly_modifiers() {
    check(
        r"
interface Model { readonly field: { run(): void }; mutable: number }
type Box<T> = { value: T };
type Descriptors<T> = { [P in keyof T]: Box<T[P]> };
type Writable<T> = { -readonly [P in keyof T]: T[P] };
type Locked<T> = { +readonly [P in keyof T]: T[P] };
declare const descriptors: Descriptors<Model>;
descriptors.field.value.run();
declare const writable: Writable<Model>;
writable.field.run();
declare const locked: Locked<Model>;
locked.mutable;
descriptors.missing;
",
        &[
            ("descriptors.field", "field", Some(("property", 2))),
            ("field.value", "value", Some(("property", 0))),
            ("value.run", "run", Some(("method", 0))),
            ("writable.field", "field", Some(("property", 0))),
            ("locked.mutable", "mutable", Some(("property", 2))),
            ("descriptors.missing", "missing", None),
        ],
    );
}

#[test]
fn substitutes_generic_callback_inputs_without_promoting_constraint_modifiers() {
    check(
        r"
interface Model { readonly field: { run(): void } }
type Box<T> = { value: T };
declare function visit<A extends Model>(input: A, callback: (d: { [P in keyof A]: Box<A[P]> }) => void): void;
declare const model: Model;
visit(model, d => d.field.value.run());
function forward<A extends Model>(input: A) { visit(input, d => d.field.value.run()); }
visit(missing, unknown => unknown.field);
",
        &[
            ("d => d.field", "field", Some(("property", 2))),
            ("input, d => d.field", "field", Some(("property", 0))),
            ("field.value.run", "run", Some(("method", 0))),
            ("unknown.field", "field", None),
        ],
    );
}

#[test]
fn keeps_remapped_keys_cycles_and_ambiguous_generic_arguments_unknown() {
    check(
        r"
interface Model { field: number }
type Renamed<T> = { [P in keyof T as `get${string & P}`]: T[P] };
declare const renamed: Renamed<Model>;
renamed.field; renamed.getfield;
type Cycle<T> = { [P in keyof Cycle<T>]: T };
declare const cycle: Cycle<Model>; cycle.field;
declare function both<T extends Model>(left: T, right: T, callback: (d: { [P in keyof T]: T[P] }) => void): void;
declare const model: Model;
both(model, missing, d => d.field);
",
        &[
            ("renamed.field", "field", None),
            ("renamed.getfield", "getfield", None),
            ("cycle.field", "field", None),
            ("d.field", "field", None),
        ],
    );
}

#[test]
fn matches_reviewed_sequence_and_mapped_property_sites() {
    check(
        include_str!("../inputs/upstream/shape-projections.ts"),
        &[
            ("const callback of", "callback", Some(("function", 3))),
            ("callback =>", "callback", Some(("function", 1))),
            ("const [getValue", "getValue", Some(("function", 3))),
            ("callback();", "callback", Some(("function", 2))),
            ("callback());", "callback", Some(("function", 0))),
            ("getValue();", "getValue", Some(("function", 2))),
            ("d.encoding", "encoding", Some(("property", 0))),
            ("d.context", "context", Some(("property", 0))),
            (
                "d.annotations.value =",
                "annotations",
                Some(("property", 0)),
            ),
            ("= d.annotations", "annotations", Some(("property", 0))),
            ("d.checks", "checks", Some(("property", 0))),
        ],
    );
}

#[test]
fn distinguishes_nested_instances_of_the_same_mapped_type() {
    check(
        r"
interface Model { readonly field: { run(): void } }
type Copy<T> = { [K in keyof T]: T[K] };
declare const nested: Copy<Copy<Model>>;
nested.field.run();
",
        &[
            ("nested.field", "field", Some(("property", 2))),
            ("field.run", "run", Some(("method", 0))),
        ],
    );
}

#[test]
fn retains_explicit_local_members_through_destructuring_an_unresolved_intersection() {
    check(
        include_str!("../inputs/precision/projected-local-member.ts"),
        &[("host.getRoot", "getRoot", Some(("method", 0)))],
    );
}

#[test]
fn finite_key_domains_keep_generic_instantiations_separate() {
    check(
        r"
type Fields<K extends string> = { [P in K]: { run(): void } };
declare const left: Fields<'first'>;
declare const right: Fields<'second'>;
left.first.run(); right.second.run();
left.second; right.first;
type Cycle = { [P in keyof Cycle]: Cycle[P] };
declare const cycle: Cycle;
cycle.missing;
",
        &[
            ("left.first", "first", Some(("property", 0))),
            ("right.second", "second", Some(("property", 0))),
            ("first.run", "run", Some(("method", 0))),
            ("second.run", "run", Some(("method", 0))),
            ("left.second", "second", None),
            ("right.first", "first", None),
            ("cycle.missing", "missing", None),
        ],
    );
}
