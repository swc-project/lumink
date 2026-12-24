use swc_next_allocator::Allocator;
use swc_next_ecma_ast::SourceType;
use swc_next_ecma_parser::{Lang, NoTokenParserConfig, Options, Parser};
use swc_next_ecma_semantic::AnalyzeOptions;

use super::{Analysis, analyze};
use crate::semantic::facts::{
    Occurrence, OccurrenceContext, OccurrenceProvenance, OccurrenceRole, SemanticModel, Span,
    SymbolKind, SymbolModifiers,
};
use crate::semantic::occurrence_set::{OccurrenceSet, finish_occurrences};

fn analyze_source_type(source: &str, lang: Lang) -> SemanticModel {
    let allocator = Allocator::default();
    let parsed = Parser::init(
        &allocator,
        source,
        Options {
            lang,
            ..Options::default()
        },
        NoTokenParserConfig,
    )
    .parse();
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    analyze(&parsed.ast)
}

fn analyze_source(source: &str) -> SemanticModel {
    analyze_source_type(source, Lang::Ts)
}

fn with_resolved_analysis<T>(source: &str, inspect: impl FnOnce(&Analysis<'_, '_>) -> T) -> T {
    let allocator = Allocator::default();
    let parsed = Parser::init(
        &allocator,
        source,
        Options {
            lang: Lang::Ts,
            source_type: SourceType::Module,
            ..Options::default()
        },
        NoTokenParserConfig,
    )
    .parse();
    assert!(parsed.diagnostics.is_empty());
    let binding = swc_next_ecma_semantic::analyze(&parsed.ast, AnalyzeOptions::default()).semantic;
    let ast = crate::ast::read(binding.ctx());
    let mut analyzer = Analysis::new(ast, binding.semantic(), true);
    crate::walk::collect(ast, &mut analyzer);
    let mut occurrences = OccurrenceSet::new(std::mem::take(&mut analyzer.occurrence_candidates));
    analyzer.resolve_symbol_summaries(&mut occurrences);
    inspect(&analyzer)
}

fn summary_passes(source: &str) -> usize {
    with_resolved_analysis(source, |analysis| analysis.summary_passes)
}

#[test]
fn repeated_branch_references_share_the_declared_union_index() {
    use std::fmt::Write as _;
    for count in [16, 32, 64] {
        let variants = (0..count)
            .map(|i| format!("{{ readonly tag: 'k{i}'; payload: {{ run(): void }} }}"))
            .collect::<Vec<_>>()
            .join(" | ");
        let mut source = format!(
            "type Input = {variants}; declare const input: Input; if (input.tag === 'k0') {{
"
        );
        for i in 0..count {
            writeln!(source, "const value{i} = input.payload; value{i}.run();").unwrap();
        }
        source.push('}');
        let builds =
            with_resolved_analysis(&source, |analysis| analysis.narrowing.index_builds.get());
        assert_eq!(
            builds, 1,
            "union size and use count must not multiply index construction"
        );
        let model = analyze_source(&source);
        for i in 0..count {
            assert_eq!(
                occurrence_in(&model, &source, &format!("value{i}.run()"), "run").kind,
                SymbolKind::Method
            );
        }
    }
}

#[test]
fn finite_mapped_keys_are_indexed_once_for_all_uses() {
    use std::fmt::Write as _;
    for count in [16, 32, 64] {
        let keys = (0..count)
            .map(|i| format!("'k{i}'"))
            .collect::<Vec<_>>()
            .join(" | ");
        let mut source = format!("type Key = {keys}; type Fields = {{ [K in Key]: {{ run(): void }} }}; declare const fields: Fields;
");
        for i in 0..count {
            writeln!(source, "const value{i} = fields.k{i}; value{i}.run();").unwrap();
        }
        let builds = with_resolved_analysis(&source, |analysis| {
            analysis.types.property_keys.borrow().domain_builds
        });
        assert_eq!(builds, 1, "a queried key must not rescan the full domain");
        let model = analyze_source(&source);
        for i in 0..count {
            assert_eq!(
                occurrence_in(&model, &source, &format!("value{i}.run()"), "run").kind,
                SymbolKind::Method
            );
        }
    }
}

#[test]
fn redeclarations_converge_without_repeating_transient_updates() {
    for repetitions in [16, 256] {
        let mut source = "const forward = target; const target = () => 1;\n".to_owned();
        source.push_str(&"var shared = () => 1; var shared = 0;\n".repeat(repetitions));
        source.push_str("forward(); shared;\n");
        assert!(
            summary_passes(&source) <= 3,
            "stable redeclarations must not add passes as the file grows"
        );
        let model = analyze_source(&source);
        let forward = occurrences(&model, &source, "forward");
        assert_eq!(forward.len(), 2);
        assert!(
            forward
                .iter()
                .all(|occurrence| occurrence.kind == SymbolKind::Function)
        );
        let shared = occurrences(&model, &source, "shared");
        assert_eq!(shared.len(), repetitions * 2 + 1);
        assert!(
            shared
                .iter()
                .all(|occurrence| occurrence.kind == SymbolKind::Variable)
        );
    }
}

#[test]
fn cyclic_sources_keep_unknown_shapes_and_converge() {
    let source = "const left = right; const right = left; left; right;";
    assert!(summary_passes(source) <= 3);
    let model = analyze_source(source);
    assert_eq!(model.occurrences().len(), 6);
    assert!(
        model
            .occurrences()
            .iter()
            .all(|occurrence| occurrence.kind == SymbolKind::Variable)
    );
}

#[test]
fn long_alias_chains_preserve_callable_shapes() {
    use std::fmt::Write as _;

    let mut source = "type Type0 = () => void;\nconst value0 = () => {};\n".to_owned();
    for index in 1..=256 {
        let previous = index - 1;
        writeln!(
            source,
            "type Type{index} = Type{previous}; const value{index} = value{previous};"
        )
        .unwrap();
    }
    source.push_str("declare const annotated: Type256; annotated(); value256();");
    let model = analyze_source(&source);
    for name in ["annotated", "value256"] {
        let call = format!("{name}()");
        assert_eq!(
            occurrence_in(&model, &source, &call, name).kind,
            SymbolKind::Function
        );
    }
}

#[test]
fn cyclic_spreads_still_resolve_own_members() {
    let source = "const object = { ...object, own() {} }; object.own(); object.missing;";
    let model = analyze_source(source);
    assert_eq!(
        occurrence_in(&model, source, "object.own()", "own").kind,
        SymbolKind::Method
    );
    assert_eq!(
        occurrence_in(&model, source, "object.missing", "missing").kind,
        SymbolKind::Property
    );
}

#[test]
fn long_spread_chains_find_the_original_member() {
    use std::fmt::Write as _;

    let mut source = "const object0 = { run() {} };\n".to_owned();
    for index in 1..=512 {
        let previous = index - 1;
        writeln!(source, "const object{index} = {{ ...object{previous} }};").unwrap();
    }
    source.push_str("object512.run();");
    let model = analyze_source(&source);
    assert_eq!(
        occurrence_in(&model, &source, "object512.run()", "run").kind,
        SymbolKind::Method
    );
}

#[test]
fn long_member_paths_resolve_the_terminal_method() {
    let source = format!(
        "interface Chain {{ readonly next: Chain; run(): void }}\n\
         declare const root: Chain; root{}.run();",
        ".next".repeat(256)
    );
    let model = analyze_source(&source);
    assert_eq!(
        occurrence_in(&model, &source, ".run()", "run").kind,
        SymbolKind::Method
    );
    assert!(
        occurrences(&model, &source, "next")
            .iter()
            .all(|occurrence| { occurrence.modifiers.contains(SymbolModifiers::READONLY) })
    );
}

fn occurrences<'a>(model: &'a SemanticModel, source: &str, text: &str) -> Vec<&'a Occurrence> {
    model
        .occurrences()
        .iter()
        .filter(|occurrence| {
            &source[occurrence.span.start as usize..occurrence.span.end as usize] == text
        })
        .collect()
}

fn occurrence_in<'a>(
    model: &'a SemanticModel,
    source: &str,
    marker: &str,
    text: &str,
) -> &'a Occurrence {
    let marker_start = source.find(marker).expect("test marker must exist");
    let text_start = marker
        .rfind(text)
        .map(|offset| marker_start + offset)
        .expect("test text must exist inside marker");
    let text_end = text_start + text.len();
    let start = u32::try_from(text_start).expect("test offset must fit in u32");
    let end = u32::try_from(text_end).expect("test offset must fit in u32");
    model
        .occurrence_at(start, end)
        .expect("test marker must have an occurrence")
}

#[test]
fn occurrence_merge_preserves_priority_and_latest_equal_priority() {
    let declaration = Occurrence {
        span: Span::new(4, 5),
        symbol: None,
        kind: SymbolKind::Variable,
        role: OccurrenceRole::Declaration,
        context: OccurrenceContext::Syntax,
        provenance: OccurrenceProvenance::Syntax,
        modifiers: SymbolModifiers::default(),
    };
    let member = Occurrence {
        kind: SymbolKind::Property,
        ..declaration
    };
    let latest = Occurrence {
        kind: SymbolKind::Method,
        ..member
    };
    let preceding = Occurrence {
        span: Span::new(1, 2),
        ..declaration
    };

    let occurrences = finish_occurrences(vec![
        (40, declaration),
        (70, member),
        (10, preceding),
        (30, declaration),
        (70, latest),
    ]);

    assert_eq!(occurrences, [preceding, latest]);
}

#[test]
fn snapshots_bindings_into_owned_symbols() {
    let source = "const value = 1; function read() { return value; }";
    let model = analyze_source(source);
    let values = occurrences(&model, source, "value");
    assert_eq!(values.len(), 2);
    assert_eq!(values[0].role, OccurrenceRole::Declaration);
    assert_eq!(values[1].role, OccurrenceRole::Reference);
    assert_eq!(values[0].symbol, values[1].symbol);
    // analyze_source has already dropped the parser's AST and allocator.
    let symbol = model.symbol(values[0].symbol.unwrap());
    assert_eq!(symbol.name, "value");
    assert_eq!(symbol.kind, SymbolKind::Variable);
    assert_eq!(symbol.definition, values[0].span);
    assert_eq!(symbol.modifiers, values[0].modifiers);
    assert!(values[0].modifiers.contains(SymbolModifiers::READONLY));
    assert!(!values[0].modifiers.contains(SymbolModifiers::LOCAL));
}

#[test]
fn exports_keep_type_facets_and_alias_targets() {
    let source = "interface Item {} export { Item as Named, type Item as TypeNamed };";
    let model = analyze_source(source);
    let item = occurrences(&model, source, "Item");
    let named = occurrences(&model, source, "Named")[0];
    let type_named = occurrences(&model, source, "TypeNamed")[0];
    assert!(
        item.iter()
            .all(|occurrence| occurrence.kind == SymbolKind::Interface)
    );
    assert_eq!(named.kind, SymbolKind::Interface);
    assert_eq!(type_named.kind, SymbolKind::Interface);
    assert_eq!(named.symbol, item[0].symbol);
    assert_eq!(type_named.symbol, item[0].symbol);

    let source = "declare function Combined(): void; interface Combined {} export { type Combined as TypeOnly };";
    let model = analyze_source(source);
    let type_only = occurrences(&model, source, "TypeOnly")[0];
    assert_eq!(type_only.kind, SymbolKind::Interface);
    assert_eq!(type_only.context, OccurrenceContext::Type);
}

#[test]
fn local_applies_only_to_nested_variables_and_functions() {
    let source =
        "function outer(parameter: string) { const local = parameter; function inner() {} }";
    let model = analyze_source(source);
    let parameter = occurrences(&model, source, "parameter");
    assert!(
        parameter
            .iter()
            .all(|occurrence| !occurrence.modifiers.contains(SymbolModifiers::LOCAL))
    );
    let local = occurrences(&model, source, "local");
    assert!(local[0].modifiers.contains(SymbolModifiers::LOCAL));
    let inner = occurrences(&model, source, "inner");
    assert!(inner[0].modifiers.contains(SymbolModifiers::LOCAL));
}

#[test]
fn exported_top_level_declarations_are_not_local() {
    let source =
        "export const value = 1; export function named() {} export default function main() {}";
    let model = analyze_source(source);
    for name in ["value", "named", "main"] {
        assert!(
            !occurrences(&model, source, name)[0]
                .modifiers
                .contains(SymbolModifiers::LOCAL),
            "{name}"
        );
    }
}

#[test]
fn exported_namespace_members_keep_local_modifiers() {
    let source = "namespace N { export const value = 1; export function named() {} }";
    let model = analyze_source(source);
    for name in ["value", "named"] {
        assert!(
            occurrences(&model, source, name)[0]
                .modifiers
                .contains(SymbolModifiers::LOCAL),
            "{name}"
        );
    }
}

#[test]
fn mapped_keys_are_type_parameter_declarations() {
    let source = "type Getters<T> = { [P in keyof T & string as `get${P}`]: T[P] };";
    let model = analyze_source(source);
    let key = occurrences(&model, source, "P")[0];
    assert_eq!(
        (key.kind, key.role),
        (SymbolKind::TypeParameter, OccurrenceRole::Declaration)
    );
}

#[test]
fn anonymous_class_initializer_has_constructable_shape() {
    let source = "const C = class <const T> { value: T };";
    let model = analyze_source(source);
    let declaration = occurrences(&model, source, "C")[0];
    assert_eq!(declaration.kind, SymbolKind::Class);
    assert!(!declaration.modifiers.contains(SymbolModifiers::READONLY));
}

#[test]
fn private_callable_fields_are_method_declarations() {
    let source = "class Foo { #foo = function() {}; foo = 1; #bar = 2; }";
    let model = analyze_source(source);
    assert_eq!(
        occurrences(&model, source, "#foo")[0].kind,
        SymbolKind::Method
    );
    assert_eq!(
        occurrences(&model, source, "#bar")[0].kind,
        SymbolKind::Property
    );
}

#[test]
fn const_assertions_supply_type_syntax_facts() {
    for source in [
        "let value = {} as const satisfies {};",
        "let value = <const>{};",
    ] {
        let model = analyze_source(source);
        let occurrence = occurrences(&model, source, "const")[0];
        assert_eq!(
            (occurrence.kind, occurrence.provenance),
            (SymbolKind::TypeAlias, OccurrenceProvenance::Syntax)
        );
    }
}

#[test]
fn missing_type_roles_do_not_invent_symbol_bindings() {
    let source = "namespace Local { type Hidden = string; }
        interface Derived extends Missing {}
        type Remote = Absent.Item;
        type Qualified = Local.Hidden; type Bare = Missing; const value = Missing;";
    let model = analyze_source(source);
    for (context, name) in [
        ("Local.Hidden", "Hidden"),
        ("Bare = Missing", "Missing"),
        ("Absent.Item", "Absent"),
    ] {
        let token = occurrence_in(&model, source, context, name);
        assert_eq!(
            (token.kind, token.provenance, token.symbol),
            (SymbolKind::TypeAlias, OccurrenceProvenance::Syntax, None)
        );
    }
    for marker in ["value = Missing", "extends Missing"] {
        let value = occurrence_in(&model, source, marker, "Missing");
        assert_eq!(value.provenance, OccurrenceProvenance::Unresolved);
    }
}

#[test]
fn imports_do_not_inherit_conflicting_local_shapes() {
    let source = "function each() {} import { each } from 'underscore';";
    let model = analyze_source(source);
    assert_eq!(
        occurrences(&model, source, "each")[1].provenance,
        OccurrenceProvenance::Unresolved
    );
}

#[test]
fn reclassifies_callable_and_constructable_values_like_typescript() {
    let source = r"
const arrow = () => 1;
let alias = arrow;
var expression = class Named {};
class Declared {}
let constructor: typeof Declared = Declared;
let callback: () => void;
";
    let model = analyze_source(source);
    for name in ["arrow", "alias", "callback"] {
        let facts = occurrences(&model, source, name);
        assert!(
            facts
                .iter()
                .all(|occurrence| occurrence.kind == SymbolKind::Function),
            "{name}"
        );
    }
    for name in ["expression", "Named", "Declared", "constructor"] {
        let facts = occurrences(&model, source, name);
        assert!(
            facts
                .iter()
                .all(|occurrence| occurrence.kind == SymbolKind::Class),
            "{name}: {facts:?}"
        );
    }
}

#[test]
fn callable_parameter_is_function_but_constructable_parameter_stays_parameter() {
    let source = "function use(callback: () => void, ctor: new () => object) { callback(); }";
    let model = analyze_source(source);
    let callback = occurrences(&model, source, "callback");
    assert!(
        callback
            .iter()
            .all(|occurrence| occurrence.kind == SymbolKind::Function)
    );
    let ctor = occurrences(&model, source, "ctor");
    assert!(
        ctor.iter()
            .all(|occurrence| occurrence.kind == SymbolKind::Parameter)
    );
}

#[test]
fn declaration_modifiers_propagate_to_references() {
    let source = "async function load() {} load(); const value = 1; value;";
    let model = analyze_source(source);
    let load = occurrences(&model, source, "load");
    assert!(
        load.iter()
            .all(|occurrence| occurrence.modifiers.contains(SymbolModifiers::ASYNC))
    );
    let value = occurrences(&model, source, "value");
    assert!(
        value
            .iter()
            .all(|occurrence| occurrence.modifiers.contains(SymbolModifiers::READONLY))
    );
}

#[test]
fn resolved_member_keeps_its_method_kind_and_modifiers() {
    let source = "class Service { async run() {} } const local = new Service(); local.run;";
    let model = analyze_source(source);
    let run = occurrences(&model, source, "run");
    assert_eq!(run.len(), 2);
    assert!(
        run.iter()
            .all(|occurrence| occurrence.kind == SymbolKind::Method)
    );
    assert!(
        run.iter()
            .all(|occurrence| occurrence.modifiers.contains(SymbolModifiers::ASYNC))
    );
    assert_eq!(run[1].provenance, OccurrenceProvenance::TypeShape);
}

#[test]
fn resolved_member_records_type_evidence_even_when_its_classification_is_unchanged() {
    let source = "interface Record { value: number; } declare const record: Record; record.value;";
    let model = analyze_source(source);
    let value = occurrence_in(&model, source, "record.value", "value");
    assert_eq!(value.kind, SymbolKind::Property);
    assert_eq!(value.role, OccurrenceRole::Reference);
    assert_eq!(value.modifiers, SymbolModifiers::default());
    assert_eq!(value.provenance, OccurrenceProvenance::TypeShape);
}

#[test]
fn resolved_member_with_modifier_only_change_uses_type_shape_provenance() {
    let source =
        "interface Record { readonly value: number; } declare const record: Record; record.value;";
    let model = analyze_source(source);
    let value = occurrence_in(&model, source, "record.value", "value");
    assert_eq!(value.kind, SymbolKind::Property);
    assert_eq!(value.role, OccurrenceRole::Reference);
    assert!(value.modifiers.contains(SymbolModifiers::READONLY));
    assert_eq!(value.provenance, OccurrenceProvenance::TypeShape);
}

#[test]
fn nullable_member_paths_keep_the_known_declaration() {
    let source = r"
interface Context { readonly label: string }
type Absent = null | undefined;
interface Box { readonly context: Context | Absent }
declare const box: Box;
box.context?.label;
box.context.label;
declare const unknownBox: { context: Context | Missing };
unknownBox.context?.label;
";
    let model = analyze_source(source);
    let readonly = occurrences(&model, source, "label")
        .iter()
        .map(|occurrence| occurrence.modifiers.contains(SymbolModifiers::READONLY))
        .collect::<Vec<_>>();
    assert_eq!(readonly, [true, true, true, false]);
}

#[test]
fn tuple_paths_resolve_only_fixed_elements() {
    let source = r"
interface Item { readonly code: string }
declare const fixed: readonly [first: Item, second?: Item, ...tail: Item[]];
declare const uncertain: readonly [...tail: Item[], last: Item];
declare const index: number;
fixed[0].code;
fixed[1]?.code;
fixed[index].code;
uncertain[0].code;
";
    let model = analyze_source(source);
    let readonly = occurrences(&model, source, "code")
        .iter()
        .map(|occurrence| occurrence.modifiers.contains(SymbolModifiers::READONLY))
        .collect::<Vec<_>>();
    assert_eq!(readonly, [true, true, true, false, false]);
}

#[test]
fn object_members_resolve_inside_and_outside_methods() {
    let source = "const object = { async run() { return this.run; } }; object.run; object.run();";
    let model = analyze_source(source);
    let run = occurrences(&model, source, "run");
    assert_eq!(run.len(), 4, "{run:#?}");
    assert!(
        run.iter()
            .all(|occurrence| occurrence.kind == SymbolKind::Method),
        "{run:#?}"
    );
    assert!(
        run.iter()
            .all(|occurrence| occurrence.modifiers.contains(SymbolModifiers::ASYNC)),
        "{run:#?}"
    );
}

#[test]
fn object_spread_copies_member_shapes_without_readonly() {
    let source = r"
interface Source { readonly value: number; method(): void; }
declare const source: Source;
const copy = { ...source };
copy.value;
copy.method();
";
    let model = analyze_source(source);
    let value = occurrence_in(&model, source, "copy.value", "value");
    assert_eq!(value.kind, SymbolKind::Property);
    assert!(!value.modifiers.contains(SymbolModifiers::READONLY));
    assert_eq!(value.provenance, OccurrenceProvenance::TypeShape);
    let method = occurrence_in(&model, source, "copy.method()", "method");
    assert_eq!(method.kind, SymbolKind::Method);
    assert_eq!(method.provenance, OccurrenceProvenance::TypeShape);
}

#[test]
fn object_spread_layers_apply_last_write_wins() {
    let source = r"
const methods = { member() {} };
const values = { member: 1 };
const methodLast = { ...values, ...methods };
methodLast.member;
const valueLast = { ...methods, ...values };
valueLast.member;
const explicitLast = { ...methods, member: 1 };
explicitLast.member;
const spreadLast = { member: 1, ...methods };
spreadLast.member;
";
    let model = analyze_source(source);
    for marker in ["methodLast.member", "spreadLast.member"] {
        let member = occurrence_in(&model, source, marker, "member");
        assert_eq!(member.kind, SymbolKind::Method, "{marker}: {member:#?}");
        assert_eq!(member.provenance, OccurrenceProvenance::TypeShape);
    }
    for marker in ["valueLast.member", "explicitLast.member"] {
        let member = occurrence_in(&model, source, marker, "member");
        assert_eq!(member.kind, SymbolKind::Property, "{marker}: {member:#?}");
        assert_eq!(member.provenance, OccurrenceProvenance::TypeShape);
    }
}

#[test]
fn unknown_object_keys_only_hide_earlier_members() {
    let source = r"
declare const key: string;
const unknownLast = { run() {}, [key]: 0 };
const explicitLast = { [key]: 0, run() {} };
unknownLast.run;
explicitLast.run;
";
    let model = analyze_source(source);
    assert_eq!(
        occurrence_in(&model, source, "unknownLast.run", "run").kind,
        SymbolKind::Property
    );
    assert_eq!(
        occurrence_in(&model, source, "explicitLast.run", "run").kind,
        SymbolKind::Method
    );
}

#[test]
fn private_names_resolve_in_the_innermost_declaring_class() {
    let source = r"
class Outer {
    test(value: object) {
        return class {
            read() { return #tag in value && this.#run(); }
            #run() { return true; }
        };
    }
    #tag = true;
    #run = false;
}";
    let model = analyze_source(source);
    let tag = occurrence_in(&model, source, "#tag in value", "#tag");
    assert_eq!(tag.kind, SymbolKind::Property);
    assert_eq!(tag.provenance, OccurrenceProvenance::TypeShape);
    let run = occurrence_in(&model, source, "this.#run()", "#run");
    assert_eq!(run.kind, SymbolKind::Method);
    assert_eq!(run.role, OccurrenceRole::Reference);
}

#[test]
fn reused_member_shape_keeps_the_occurrences_call_context() {
    let source = r"
interface Callable { (): void; tag: number; }
declare const object: { run: Callable };
object.run;
object.run();
";
    let model = analyze_source(source);
    assert_eq!(
        occurrence_in(&model, source, "object.run;", "run").kind,
        SymbolKind::Property
    );
    assert_eq!(
        occurrence_in(&model, source, "object.run()", "run").kind,
        SymbolKind::Method
    );
}

#[test]
fn reused_receiver_distinguishes_this_scopes_during_spread_lookup() {
    let source = r"
const copy = { ...this };
class Value { item = 1; read() { copy.item; } }
class Method { item() {} read() { copy.item; } }
";
    let model = analyze_source(source);
    let kinds = occurrences(&model, source, "item")
        .into_iter()
        .filter(|occurrence| occurrence.role == OccurrenceRole::Reference)
        .map(|occurrence| occurrence.kind)
        .collect::<Vec<_>>();
    assert_eq!(kinds, [SymbolKind::Property, SymbolKind::Method]);
}

#[test]
fn object_spread_does_not_flatten_union_only_members() {
    let source = r"
type Source = { left(): void } | { right(): void };
declare const source: Source;
const copy = { ...source };
copy.left;
copy.right;
";
    let model = analyze_source(source);
    for marker in ["copy.left", "copy.right"] {
        let name = marker.rsplit_once('.').unwrap().1;
        let member = occurrence_in(&model, source, marker, name);
        assert_eq!(member.kind, SymbolKind::Property, "{marker}: {member:#?}");
        assert_eq!(member.provenance, OccurrenceProvenance::Syntax);
    }
}

#[test]
fn merged_class_resolves_exported_namespace_members() {
    let source = "class Facet {} namespace Facet { export const member = 1; } Facet.member;";
    let model = analyze_source(source);
    let member = occurrences(&model, source, "member");
    assert_eq!(
        member.len(),
        2,
        "symbols={:#?}; occurrences={member:#?}",
        model.symbols()
    );
    assert!(
        member.iter().all(|occurrence| {
            occurrence.kind == SymbolKind::Variable
                && occurrence.modifiers.contains(SymbolModifiers::READONLY)
                && occurrence.modifiers.contains(SymbolModifiers::LOCAL)
        }),
        "symbols={:#?}; occurrences={member:#?}",
        model.symbols()
    );
}

#[test]
fn import_equals_aliases_are_namespace_references() {
    let source = r"
namespace First { export const value = 1; }
import Second = First;
export import Third = Second;
Third.value;
";
    let model = analyze_source(source);

    let first = occurrences(&model, source, "First");
    assert_eq!(first.len(), 2, "{first:#?}");
    assert_eq!(first[0].role, OccurrenceRole::Declaration);
    assert_eq!(first[1].role, OccurrenceRole::Reference);
    assert!(
        first
            .iter()
            .all(|occurrence| occurrence.kind == SymbolKind::Namespace),
        "{first:#?}"
    );

    for name in ["Second", "Third"] {
        let aliases = occurrences(&model, source, name);
        assert_eq!(aliases.len(), 2, "{name}: {aliases:#?}");
        assert!(
            aliases.iter().all(|occurrence| {
                occurrence.kind == SymbolKind::Namespace
                    && occurrence.role == OccurrenceRole::Reference
                    && occurrence.modifiers == SymbolModifiers::default()
            }),
            "{name}: {aliases:#?}"
        );
        assert_eq!(aliases[0].symbol, aliases[1].symbol, "{name}: {aliases:#?}");
    }
}

#[test]
fn ambient_imports_resolve_later_declarations_without_exposing_private_bindings() {
    let source = r"
declare module 'consumer' {
    import A = require('public');
    import B = require('filtered');
    let value: A.Item | B.Hidden;
}
declare module 'public' { class Item {} }
declare module 'filtered' { class Hidden {} export {}; }
";
    let model = analyze_source(source);
    let public = occurrence_in(&model, source, "A.Item", "Item");
    let hidden = occurrence_in(&model, source, "B.Hidden", "Hidden");
    assert_eq!(public.kind, SymbolKind::Class);
    assert_eq!(hidden.symbol, None);
}

#[test]
fn import_equals_member_lookup_follows_qualified_alias_chains() {
    let source = r"
namespace Root {
    export namespace Branch { export const member = 1; }
}
import First = Root;
import Second = First.Branch;
import Third = Second;
Third.member;
";
    let model = analyze_source(source);

    for name in ["First", "Second", "Third"] {
        let aliases = occurrences(&model, source, name);
        assert!(
            aliases
                .iter()
                .all(|occurrence| occurrence.kind == SymbolKind::Namespace),
            "{name}: {aliases:#?}"
        );
    }

    let members = occurrences(&model, source, "member");
    assert_eq!(members.len(), 2, "{members:#?}");
    assert!(
        members.iter().all(|occurrence| {
            occurrence.kind == SymbolKind::Variable
                && occurrence.modifiers.contains(SymbolModifiers::READONLY)
                && occurrence.modifiers.contains(SymbolModifiers::LOCAL)
        }),
        "{members:#?}"
    );
    assert_eq!(members[0].role, OccurrenceRole::Declaration);
    assert_eq!(members[1].role, OccurrenceRole::Reference);
    assert_eq!(members[0].symbol, members[1].symbol);
}

#[test]
fn long_qualified_type_names_keep_the_alias_declaration() {
    let source = format!("type Alias = Root{};", ".Branch".repeat(256));
    let model = analyze_source(&source);
    assert_eq!(
        occurrences(&model, &source, "Alias")[0].kind,
        SymbolKind::TypeAlias
    );
}

#[test]
fn long_qualified_type_queries_resolve_the_terminal_member() {
    let source = format!(
        "namespace Root {{ export const next = Root; export function run() {{}} }}\n\
         declare const callback: typeof Root{}.run; callback();",
        ".next".repeat(256)
    );
    let model = analyze_source(&source);
    let terminal = occurrence_in(&model, &source, ".run;", "run");
    assert_eq!(terminal.kind, SymbolKind::Function);
    assert_eq!(
        terminal.symbol,
        occurrences(&model, &source, "run")[0].symbol
    );
    assert_eq!(
        occurrence_in(&model, &source, "callback()", "callback").kind,
        SymbolKind::Function
    );
}

#[test]
fn accessors_are_properties_and_constructor_is_not_a_semantic_token() {
    let source = r"
class Service {
    constructor() {}
    get value() { return 1; }
    set value(next: number) {}
    method() {}
}
const object = { get item() { return 1; }, set item(next) {}, method() {} };
";
    let model = analyze_source(source);
    let constructor = occurrences(&model, source, "constructor");
    assert_eq!(constructor.len(), 1);
    assert_eq!(constructor[0].kind, SymbolKind::Unknown);
    for name in ["value", "item"] {
        assert!(
            occurrences(&model, source, name)
                .iter()
                .all(|occurrence| occurrence.kind == SymbolKind::Property)
        );
    }
    assert!(
        occurrences(&model, source, "method")
            .iter()
            .all(|occurrence| occurrence.kind == SymbolKind::Method)
    );
}

#[test]
fn object_shorthand_is_a_property_declaration_with_type_reclassification() {
    let source = "const value = 1; const callback = () => {}; const object = { value, callback };";
    let model = analyze_source(source);
    let value = occurrences(&model, source, "value");
    assert_eq!(value.len(), 2);
    assert_eq!(value[1].kind, SymbolKind::Property);
    assert_eq!(value[1].role, OccurrenceRole::Declaration);
    let callback = occurrences(&model, source, "callback");
    assert_eq!(callback.len(), 2);
    assert_eq!(callback[1].kind, SymbolKind::Method);
    assert_eq!(callback[1].role, OccurrenceRole::Declaration);
}

#[test]
fn destructuring_assignment_keys_are_independent_of_the_source_type() {
    let source = r"
declare const known: { f(): void };
declare const unknownSource: any;
let f;
({ f } = known);
({ outer: [{ f }] } = unknownSource);
";
    let model = analyze_source(source);
    for marker in ["{ f } = known", "[{ f }]"] {
        let key = occurrence_in(&model, source, marker, "f");
        assert_eq!(key.kind, SymbolKind::Property);
        assert_eq!(key.role, OccurrenceRole::Declaration);
    }
}

#[test]
fn jsx_markup_stays_out_of_semantic_facts_while_expressions_resolve() {
    let source =
        "const value = 1; const view = <Component {...{key: value}} prop={value} />; missing;";
    let model = analyze_source_type(source, Lang::Tsx);
    let component = occurrences(&model, source, "Component");
    assert!(component.is_empty());
    let property = occurrences(&model, source, "prop");
    assert!(property.is_empty());
    assert!(occurrences(&model, source, "key").is_empty());
    let value = occurrences(&model, source, "value");
    assert_eq!(value.len(), 2);
    assert_eq!(value[0].provenance, OccurrenceProvenance::Binding);
    assert_eq!(value[1].provenance, OccurrenceProvenance::Binding);
    let missing = occurrences(&model, source, "missing");
    assert_eq!(missing[0].provenance, OccurrenceProvenance::Unresolved);
}

#[test]
fn generic_function_constraints_drive_member_resolution() {
    let source = r"
interface Leaf { readonly value: number; method(): void; }
function constrained<T extends Leaf>(input: T) { input.value; input.method(); }
";
    let model = analyze_source(source);
    let value = occurrences(&model, source, "value");
    assert_eq!(value.len(), 2, "{value:#?}");
    assert_eq!(value[1].kind, SymbolKind::Property);
    assert!(value[1].modifiers.contains(SymbolModifiers::READONLY));
    let method = occurrences(&model, source, "method");
    assert_eq!(method.len(), 2, "{method:#?}");
    assert_eq!(method[1].kind, SymbolKind::Method);
}

#[test]
fn direct_generic_calls_infer_unique_type_parameters_from_arguments() {
    let source = r"
declare function identity<T>(value: T): T;
const inferred = identity({ value: 1, method() {} });
inferred.method();
identity({ direct() {} }).direct();
declare function second<T, U>(left: T, right: U): U;
second({ ignored() {} }, { chosen() {} }).chosen();
";
    let model = analyze_source(source);

    for (marker, name) in [
        ("inferred.method()", "method"),
        ("}).direct()", "direct"),
        ("}).chosen()", "chosen"),
    ] {
        let member = occurrence_in(&model, source, marker, name);
        assert_eq!(member.kind, SymbolKind::Method, "{marker}: {member:#?}");
        assert_eq!(
            member.provenance,
            OccurrenceProvenance::TypeShape,
            "{marker}: {member:#?}"
        );
    }
}

#[test]
fn generic_call_inference_rejects_unsupported_signatures() {
    let source = r"
interface Box<T> { item: T; }
interface Leaf { leaf(): void; }
declare const box: Box<{ nestedMember(): void }>;
declare function nested<T>(value: Box<T>): T;
nested(box).nestedMember;
declare function repeated<T>(left: T, right: T): T;
repeated({ repeatedMember() {} }, { repeatedMember() {} }).repeatedMember;
declare function constrained<T extends Leaf>(value: T): T;
constrained({ constrainedMember() {} }).constrainedMember;
declare function defaulted<T = Leaf>(value: T): T;
defaulted({ defaultedMember() {} }).defaultedMember;
declare function overloaded<T>(value: T): T;
declare function overloaded(value: number): number;
overloaded({ overloadedMember() {} }).overloadedMember;
declare function parenthesized<T>(value: (T)): T;
parenthesized({ parenthesizedMember() {} }).parenthesizedMember;
";
    let model = analyze_source(source);

    for (marker, name) in [
        ("nested(box).nestedMember", "nestedMember"),
        (").repeatedMember;", "repeatedMember"),
        (").constrainedMember;", "constrainedMember"),
        (").defaultedMember;", "defaultedMember"),
        (").overloadedMember;", "overloadedMember"),
        (").parenthesizedMember;", "parenthesizedMember"),
    ] {
        let member = occurrence_in(&model, source, marker, name);
        assert_eq!(member.kind, SymbolKind::Property, "{marker}: {member:#?}");
        assert_eq!(
            member.provenance,
            OccurrenceProvenance::Syntax,
            "{marker}: {member:#?}"
        );
    }
}

#[test]
fn generic_call_inference_rejects_unsupported_call_forms() {
    let source = r"
declare function identity<T>(value: T): T;
identity<{ explicitMember(): void }>({ explicitMember() {} }).explicitMember;
declare const tuple: [{ spreadMember(): void }];
identity(...tuple).spreadMember;
identity().missingMember;
identity({ extraMember() {} }, 0).extraMember;
const alias = identity;
alias({ aliasMember() {} }).aliasMember;
declare function optional<T>(value?: T): T;
optional({ optionalMember() {} }).optionalMember;
declare function rest<T>(...values: T[]): T;
rest({ restMember() {} }).restMember;
";
    let model = analyze_source(source);

    for (marker, name) in [
        (").explicitMember;", "explicitMember"),
        ("identity(...tuple).spreadMember", "spreadMember"),
        ("identity().missingMember", "missingMember"),
        (").extraMember;", "extraMember"),
        (").aliasMember;", "aliasMember"),
        (").optionalMember;", "optionalMember"),
        (").restMember;", "restMember"),
    ] {
        let member = occurrence_in(&model, source, marker, name);
        assert_eq!(member.kind, SymbolKind::Property, "{marker}: {member:#?}");
        assert_eq!(
            member.provenance,
            OccurrenceProvenance::Syntax,
            "{marker}: {member:#?}"
        );
    }
}

#[test]
fn contextual_object_this_uses_the_annotation_shape() {
    let source = r"
interface Contextual { readonly value: number; }
const contextual: Contextual = { value: 1, read() { return this.value; } };
contextual.value;
";
    let model = analyze_source(source);
    let value = occurrences(&model, source, "value");
    assert_eq!(value.len(), 4, "{value:#?}");
    assert!(!value[1].modifiers.contains(SymbolModifiers::READONLY));
    assert!(value[2].modifiers.contains(SymbolModifiers::READONLY));
    assert!(value[3].modifiers.contains(SymbolModifiers::READONLY));
}

#[test]
fn super_uses_the_base_static_shape() {
    let source = r"
class Base { static readonly value = 1; }
class Derived extends Base { static { super.value; } }
";
    let model = analyze_source(source);
    let value = occurrences(&model, source, "value");
    assert_eq!(value.len(), 2, "{value:#?}");
    assert_eq!(value[1].kind, SymbolKind::Property);
    assert!(value[1].modifiers.contains(SymbolModifiers::READONLY));
    assert!(value[1].modifiers.contains(SymbolModifiers::STATIC));
}

#[test]
fn arrow_and_nested_function_have_distinct_this_scopes() {
    let source = r"
class Example {
    static readonly value = 1;
    static read() {
        const arrow = () => this.value;
        function nested() { return this.value; }
        const object = {
            value: this.value,
            arrow: () => this.value,
            read() { return this.value; },
        };
        return this.value;
    }
}
";
    let model = analyze_source(source);
    let readonly = occurrences(&model, source, "value")
        .into_iter()
        .filter(|occurrence| occurrence.role == OccurrenceRole::Reference)
        .map(|occurrence| occurrence.modifiers.contains(SymbolModifiers::READONLY))
        .collect::<Vec<_>>();
    assert_eq!(readonly, [true, false, true, true, false, true]);
}

#[test]
fn writes_to_a_receiver_disable_its_discriminant_fact() {
    let source = r#"
interface Left { readonly tag: "left"; readonly only: number }
interface Right { readonly tag: "right" }
function read(value: Left | Right, replacement: Right) {
    if (value.tag === "left") {
        value = replacement;
        value.only;
    }
}
"#;
    let model = analyze_source(source);
    let member = occurrence_in(&model, source, "value.only", "only");
    assert_eq!(member.provenance, OccurrenceProvenance::Syntax);
    assert!(!member.modifiers.contains(SymbolModifiers::READONLY));
}

#[test]
fn instanceof_evidence_survives_evaluating_the_right_hand_side() {
    let source = r"
interface Tracker { run(): void }
class Concrete implements Tracker {
    readonly inner?: Tracker;
    run() {}
}
function walk(value: Tracker | undefined) {
    while (value instanceof Concrete) {
        value = value.inner;
        value?.inner;
    }
}
";
    let model = analyze_source(source);
    let readonly = occurrences(&model, source, "inner")
        .iter()
        .map(|occurrence| occurrence.modifiers.contains(SymbolModifiers::READONLY))
        .collect::<Vec<_>>();
    assert_eq!(readonly, [true, true, false]);
}

#[test]
fn predicate_refinements_keep_known_declared_members() {
    let source = r"
interface Original { readonly original: string }
interface Refined { readonly extra: string }
function read(value: Original) {
    if (isRefined(value)) {
        value.original;
        value.extra;
    }
}
declare function isRefined(value: unknown): value is Refined;
";
    let model = analyze_source(source);
    for name in ["original", "extra"] {
        let member = occurrence_in(&model, source, &format!("value.{name}"), name);
        assert!(member.modifiers.contains(SymbolModifiers::READONLY));
    }
}

#[test]
fn this_parameter_is_a_parameter_declaration() {
    let source = "interface Instance {} function Legacy(this: Instance) {}";
    let model = analyze_source(source);
    let this = occurrences(&model, source, "this");
    assert_eq!(this.len(), 1, "{this:#?}");
    assert_eq!(this[0].kind, SymbolKind::Parameter);
    assert_eq!(this[0].role, OccurrenceRole::Declaration);
}

#[test]
fn merged_function_interface_uses_the_type_facet_in_type_context() {
    let source = "function Facet() {} interface Facet {} let value: Facet;";
    let model = analyze_source(source);
    let facet = occurrences(&model, source, "Facet");
    assert_eq!(facet.len(), 3, "{facet:#?}");
    assert_eq!(facet[0].kind, SymbolKind::Function);
    assert_eq!(facet[1].kind, SymbolKind::Interface);
    assert_eq!(facet[2].kind, SymbolKind::Interface);
    assert!(
        facet
            .iter()
            .all(|occurrence| !occurrence.modifiers.contains(SymbolModifiers::READONLY))
    );
}

#[test]
fn construct_signatures_propagate_their_declared_instance_type() {
    let source = r"
interface Instance { readonly value: number; invoke(): void; }
interface Constructor { new (): Instance; }
declare const constructor: Constructor;
const constructed = new constructor();
constructed.value;
constructed.invoke();
";
    let model = analyze_source(source);
    let value = occurrences(&model, source, "value");
    assert_eq!(value.len(), 2, "{value:#?}");
    assert_eq!(value[1].kind, SymbolKind::Property);
    assert!(value[1].modifiers.contains(SymbolModifiers::READONLY));
    assert_eq!(value[1].provenance, OccurrenceProvenance::TypeShape);
    let invoke = occurrences(&model, source, "invoke");
    assert_eq!(invoke.len(), 2, "{invoke:#?}");
    assert_eq!(invoke[1].kind, SymbolKind::Method);
}

#[test]
fn declared_method_results_keep_generic_substitutions_through_calls() {
    let source = r"
interface Leaf { readonly value: number; invoke(): void; }
interface Box<T> { get(): T; }
declare const box: Box<Leaf>;
box.get().value;
class Holder<T> { read(): T { throw 0; } }
declare const holder: Holder<Leaf>;
holder.read().invoke();
";
    let model = analyze_source(source);
    let value = occurrences(&model, source, "value");
    assert_eq!(value.len(), 2, "{value:#?}");
    assert!(value[1].modifiers.contains(SymbolModifiers::READONLY));
    let invoke = occurrences(&model, source, "invoke");
    assert_eq!(invoke.len(), 2, "{invoke:#?}");
    assert_eq!(invoke[1].kind, SymbolKind::Method);
    assert_eq!(invoke[1].provenance, OccurrenceProvenance::TypeShape);
}

#[test]
fn simple_arrow_and_explicit_function_results_feed_member_chains() {
    let source = r"
class Box { readonly value = 1; method() {} }
const makeBox = () => new Box();
const made = makeBox();
made.value;
made.method();
declare function declared(): Box;
declared().value;
";
    let model = analyze_source(source);
    let value = occurrences(&model, source, "value");
    assert_eq!(value.len(), 3, "{value:#?}");
    assert!(
        value
            .iter()
            .all(|occurrence| occurrence.modifiers.contains(SymbolModifiers::READONLY)),
        "{value:#?}"
    );
    let method = occurrences(&model, source, "method");
    assert_eq!(method.len(), 2, "{method:#?}");
    assert_eq!(method[1].kind, SymbolKind::Method);
}

#[test]
fn union_type_literals_do_not_leak_members_between_anonymous_owners() {
    let source = r"
type Either = { readonly left: number } | { right: string };
declare const either: Either;
either.left;
either.right;
";
    let model = analyze_source(source);

    for name in ["left", "right"] {
        let members = occurrences(&model, source, name);
        assert_eq!(members.len(), 2, "{name}: {members:#?}");
        assert_eq!(members[1].provenance, OccurrenceProvenance::Syntax);
        assert_eq!(members[1].modifiers, SymbolModifiers::default());
    }
}

#[test]
fn callable_intersection_keeps_its_unique_anonymous_member_fact() {
    let source = r"
type Callable = (() => void) & { readonly tag: string };
declare const callable: Callable;
callable;
callable();
callable.tag;
";
    let model = analyze_source(source);

    let callable = occurrences(&model, source, "callable");
    assert_eq!(callable.len(), 4, "{callable:#?}");
    assert!(callable.iter().all(|occurrence| {
        occurrence.kind == SymbolKind::Function
            && occurrence.modifiers.contains(SymbolModifiers::READONLY)
    }));

    let tag = occurrences(&model, source, "tag");
    assert_eq!(tag.len(), 2, "{tag:#?}");
    assert!(
        tag.iter()
            .all(|occurrence| occurrence.kind == SymbolKind::Property
                && occurrence.modifiers.contains(SymbolModifiers::READONLY)),
        "{tag:#?}"
    );
    assert_eq!(tag[1].provenance, OccurrenceProvenance::TypeShape);
}

#[test]
fn anonymous_type_literal_instances_keep_outer_generic_substitutions() {
    let source = r"
interface Leaf { readonly value: number; }
type Box<T> = { item: T };
declare const box: Box<Leaf>;
box.item.value;
";
    let model = analyze_source(source);

    let item = occurrences(&model, source, "item");
    assert_eq!(item.len(), 2, "{item:#?}");
    assert_eq!(item[1].provenance, OccurrenceProvenance::TypeShape);

    let value = occurrences(&model, source, "value");
    assert_eq!(value.len(), 2, "{value:#?}");
    assert!(value[1].modifiers.contains(SymbolModifiers::READONLY));
    assert_eq!(value[1].provenance, OccurrenceProvenance::TypeShape);
}

#[test]
fn shared_binding_paths_are_evaluated_once_per_summary_pass() {
    let depth = 32;
    let width = 80;
    let fields = (0..width)
        .map(|i| format!("f{i}: () => void"))
        .collect::<Vec<_>>()
        .join(",");
    let names = (0..width)
        .map(|i| format!("f{i}"))
        .collect::<Vec<_>>()
        .join(",");
    let shape = format!(
        "{}{{{fields}}}{}",
        "{ next: ".repeat(depth),
        "}".repeat(depth)
    );
    let pattern = format!(
        "{}{{{names}}}{}",
        "{ next: ".repeat(depth),
        "}".repeat(depth)
    );
    let source = format!("declare const input: {shape}; const {pattern} = input;");
    let allocator = Allocator::default();
    let parsed = Parser::init(
        &allocator,
        &source,
        Options {
            lang: Lang::Ts,
            ..Options::default()
        },
        NoTokenParserConfig,
    )
    .parse();
    assert!(parsed.diagnostics.is_empty());
    let binding = swc_next_ecma_semantic::analyze(&parsed.ast, AnalyzeOptions::default()).semantic;
    let ast = crate::ast::read(binding.ctx());
    let mut analyzer = Analysis::new(ast, binding.semantic(), true);
    crate::walk::collect(ast, &mut analyzer);
    let mut occurrences = OccurrenceSet::new(std::mem::take(&mut analyzer.occurrence_candidates));
    analyzer.resolve_symbol_summaries(&mut occurrences);
    assert_eq!(
        analyzer.types.projections.evaluations.get(),
        (depth + width) * analyzer.summary_passes
    );
    for i in 0..width {
        let name = format!("f{i}");
        let declaration = analyzer
            .binder
            .iter_symbols()
            .find(|entry| analyzer.ast.get_wtf8(entry.symbol.name).as_str() == Some(name.as_str()))
            .unwrap();
        assert!(
            analyzer
                .types
                .summaries
                .get(declaration.id)
                .unwrap()
                .callable
        );
    }
}

#[test]
fn generic_binding_projections_do_not_reuse_the_default_substitution_cache() {
    use super::super::type_view::{TypeSummary, TypeView};
    use super::query::TypeQuery;
    use std::borrow::Cow;
    let source =
        "function select<T>(input: T) { const pair: [T] = [input]; const [value] = pair; }";
    let allocator = Allocator::default();
    let parsed = Parser::init(
        &allocator,
        source,
        Options {
            lang: Lang::Ts,
            ..Options::default()
        },
        NoTokenParserConfig,
    )
    .parse();
    let binding = swc_next_ecma_semantic::analyze(&parsed.ast, AnalyzeOptions::default()).semantic;
    let ast = crate::ast::read(binding.ctx());
    let mut analyzer = Analysis::new(ast, binding.semantic(), true);
    crate::walk::collect(ast, &mut analyzer);
    let mut occurrences = OccurrenceSet::new(std::mem::take(&mut analyzer.occurrence_candidates));
    analyzer.resolve_symbol_summaries(&mut occurrences);
    let symbol = |name| {
        analyzer
            .binder
            .iter_symbols()
            .find(|entry| analyzer.ast.get_wtf8(entry.symbol.name).as_str() == Some(name))
            .unwrap()
            .id
    };
    let parameter = symbol("T");
    let value = symbol("value");
    for expected in [TypeSummary::FUNCTION, TypeSummary::CLASS] {
        let bindings = vec![(
            parameter,
            TypeView::from_summary(expected, Cow::Borrowed(&[])),
        )];
        let projected = analyzer.value_space_view(value, &[], &bindings, &TypeQuery::new());
        assert_eq!(analyzer.type_summary(&projected), expected);
    }
}
