//! Declaration identities and shallow type constructors, following gopls v0.24.0.
//!
//! This is a single-file scope analysis, not an assignability checker. Types
//! retain only the constructors, local members and results needed to classify
//! occurrences. No filesystem or language server is used during collection.

use std::collections::{HashMap, HashSet};
use std::num::NonZeroU32;
use std::ops::Range;

use lumink_core::{Legend, SemanticFallback};
use lumink_parser_go::token::{Operator, TokenKind};
use lumink_parser_go::{Output, Token, TokenId};

mod bindings;
mod docs;
mod events;
mod members;
mod substitution;
mod tokens;

use bindings::Bindings;
use events::analyze_events;
pub(super) use tokens::Projection;

pub(super) const LEGEND: Legend = Legend {
    token_types: &[
        "namespace",
        "type",
        "typeParameter",
        "parameter",
        "property",
        "variable",
        "function",
        "method",
        "macro",
        "keyword",
        "comment",
        "string",
        "number",
        "operator",
        "label",
    ],
    token_modifiers: &[
        "definition",
        "readonly",
        "defaultLibrary",
        "static",
        "array",
        "bool",
        "chan",
        "format",
        "interface",
        "map",
        "number",
        "pointer",
        "signature",
        "slice",
        "string",
        "struct",
        "shadowing",
    ],
};

const DEFINITION: u32 = 1;
const READONLY: u32 = 1 << 1;
const STATIC: u32 = 1 << 3;
const ARRAY: u32 = 1 << 4;
const BOOL: u32 = 1 << 5;
const CHAN: u32 = 1 << 6;
const FORMAT: u32 = 1 << 7;
const INTERFACE: u32 = 1 << 8;
const MAP: u32 = 1 << 9;
const NUMBER: u32 = 1 << 10;
const POINTER: u32 = 1 << 11;
const SIGNATURE: u32 = 1 << 12;
const SLICE: u32 = 1 << 13;
const STRING: u32 = 1 << 14;
const STRUCT: u32 = 1 << 15;
const SHADOWING: u32 = 1 << 16;

type TypeId = usize;
type SymbolId = usize;
type Scope<'a> = HashMap<&'a str, SymbolId>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind {
    Namespace = 0,
    Type = 1,
    TypeParameter = 2,
    Parameter = 3,
    Property = 4,
    Variable = 5,
    Function = 6,
    Method = 7,
    String = 11,
    Label = 14,
}

impl Kind {
    const fn name(self) -> &'static str {
        LEGEND.token_types[self as usize]
    }
}

const fn modifier_name(bit: u32) -> &'static str {
    assert!(bit.is_power_of_two());
    LEGEND.token_modifiers[bit.trailing_zeros() as usize]
}

// Use the same token IDs and modifier bits as the Go projection.
pub(super) const FALLBACKS: &[SemanticFallback] = &[
    SemanticFallback::new(
        Some(Kind::Variable.name()),
        &[modifier_name(READONLY)],
        &["constant"],
    ),
    SemanticFallback::new(
        Some(Kind::String.name()),
        &[modifier_name(FORMAT)],
        &["string.special"],
    ),
];

enum Type<'a> {
    Unknown,
    Basic(u32),
    Untyped(u32),
    Parameter,
    Symbol(SymbolId),
    Named {
        underlying: TypeId,
        params: Vec<TypeId>,
    },
    Instance {
        base: TypeId,
        arguments: Vec<TypeId>,
    },
    Pointer(TypeId),
    Array(TypeId),
    Slice(TypeId),
    Map(TypeId, TypeId),
    Channel(TypeId),
    Struct(Scope<'a>),
    Interface(Scope<'a>),
    Signature {
        params: Vec<TypeId>,
        results: Vec<TypeId>,
        generics: Vec<TypeId>,
        variadic: bool,
    },
    Namespace(Scope<'a>),
    Tuple(Vec<TypeId>),
}

#[derive(Clone, Copy)]
struct Name<'a> {
    id: usize,
    name: &'a str,
}

struct Symbol {
    reference: Option<TypeId>,
    kind: Kind,
    typ: TypeId,
    modifiers: u32,
    builtin: bool,
}

#[derive(Clone, Copy)]
struct Occurrence {
    token: TokenId,
    symbol: SymbolId,
    typ: Option<TypeId>,
    modifiers: u32,
}

// Only resolved identifiers need a symbol or a specialized member type.
// Token IDs are dense, but most tokens never acquire an occurrence.
struct Occurrences {
    slots: Vec<Option<NonZeroU32>>,
    entries: Vec<Occurrence>,
}

impl Occurrences {
    fn new(tokens: usize) -> Self {
        Self {
            slots: vec![None; tokens],
            entries: Vec::with_capacity(tokens / 4),
        }
    }

    fn get(&self, token: usize) -> Option<&Occurrence> {
        let index = self.slots[token]?;
        Some(&self.entries[index.get() as usize - 1])
    }

    fn record(&mut self, token: usize, symbol: SymbolId, typ: Option<TypeId>, modifiers: u32) {
        let entry = Occurrence {
            token: token as TokenId,
            symbol,
            typ,
            modifiers,
        };
        if let Some(index) = self.slots[token] {
            self.entries[index.get() as usize - 1] = entry;
        } else {
            // At most one entry per physical token in a u32-sized source.
            self.entries.push(entry);
            self.slots[token] = NonZeroU32::new(self.entries.len() as u32);
        }
    }
}

#[derive(Clone, Copy)]
struct Classification {
    kind: Kind,
    modifiers: u32,
    builtin: bool,
}

/// Byte ranges are relative to the opening quote of the original literal.
enum StringRole {
    Import(Option<Range<usize>>),
    Format(Vec<Range<usize>>),
}

/// Binding facts for one lexer token, shared by the semantic and syntax projections.
#[derive(Clone, Copy, Default)]
pub(super) struct TokenFacts<'a> {
    name: Option<&'a Classification>,
    string: Option<&'a StringRole>,
    operator: bool,
}

impl TokenFacts<'_> {
    pub(super) fn builtin(self) -> Option<Kind> {
        self.name.filter(|mark| mark.builtin).map(|mark| mark.kind)
    }
}

// Consume the parser output so section storage is released before either
// projection allocates its result. Only binding information can disambiguate
// type operands in expressions such as *T and new(T).
pub(super) fn resolve(source: &str, mut output: Output) -> (Vec<Token>, Facts) {
    let facts = analyze_events(source, &output);
    for mark in output.type_candidates {
        if facts.is_type(mark.root as usize)
            && mark.builtin.is_none_or(|id| facts.is_builtin(id as usize))
        {
            output.tokens[mark.id as usize].structural_role = Some(mark.role);
        }
    }
    (output.tokens, facts)
}

/// Dense tables use the parser's physical token IDs.
pub(super) struct Facts {
    marks: Vec<Option<Classification>>,
    doc_links: Vec<docs::Mark>,
    strings: HashMap<usize, StringRole>,
    operators: Vec<bool>,
}

impl Facts {
    #[inline(always)]
    pub(super) fn for_token(&self, id: usize, kind: TokenKind) -> TokenFacts<'_> {
        let mut facts = TokenFacts::default();
        match kind {
            TokenKind::Ident => facts.name = self.marks[id].as_ref(),
            TokenKind::String => facts.string = self.strings.get(&id),
            _ => facts.operator = self.operators[id],
        }
        facts
    }

    fn is_builtin(&self, id: usize) -> bool {
        self.marks[id].is_some_and(|mark| mark.builtin)
    }

    fn is_type(&self, id: usize) -> bool {
        self.marks[id].is_some_and(|mark| matches!(mark.kind, Kind::Type | Kind::TypeParameter))
    }
}

// Literal expressions and their default types share immutable graph nodes.
// Named types and type parameters still get a distinct identity.
struct Scalar {
    untyped: TypeId,
    default: TypeId,
}

impl Scalar {
    fn new(types: &mut Vec<Type<'_>>, flag: u32) -> Self {
        let untyped = types.len();
        types.push(Type::Untyped(flag));
        let default = types.len();
        types.push(Type::Basic(flag));
        Self { untyped, default }
    }
}

struct Analysis<'a> {
    number: Scalar,
    string: Scalar,
    boolean: Scalar,
    bindings: Bindings<'a>,
    symbols: Vec<Symbol>,
    types: Vec<Type<'a>>,
    occurrences: Occurrences,
    fallback: Vec<Option<Classification>>,
    member_path: members::MemberPath,
    methods: HashMap<TypeId, Scope<'a>>,
    embedded: HashMap<TypeId, Vec<TypeId>>,
    strings: HashMap<usize, StringRole>,
    operators: Vec<bool>,
}

impl<'a> Analysis<'a> {
    fn new(token_count: usize) -> Self {
        // Every file starts with the predeclared types, values and functions.
        const INITIAL_CAPACITY: usize = 64;
        let mut types = Vec::with_capacity(INITIAL_CAPACITY);
        types.push(Type::Unknown);
        let mut result = Self {
            number: Scalar::new(&mut types, NUMBER),
            string: Scalar::new(&mut types, STRING),
            boolean: Scalar::new(&mut types, BOOL),
            bindings: Bindings::new(INITIAL_CAPACITY),
            symbols: Vec::with_capacity(INITIAL_CAPACITY),
            types,
            fallback: vec![None; token_count],
            occurrences: Occurrences::new(token_count),
            member_path: members::MemberPath::default(),
            methods: HashMap::new(),
            embedded: HashMap::new(),
            strings: HashMap::new(),
            operators: vec![false; token_count],
        };
        for (name, flag) in [
            ("bool", BOOL),
            ("string", STRING),
            ("byte", NUMBER),
            ("rune", NUMBER),
            ("int", NUMBER),
            ("int8", NUMBER),
            ("int16", NUMBER),
            ("int32", NUMBER),
            ("int64", NUMBER),
            ("uint", NUMBER),
            ("uint8", NUMBER),
            ("uint16", NUMBER),
            ("uint32", NUMBER),
            ("uint64", NUMBER),
            ("uintptr", NUMBER),
            ("float32", NUMBER),
            ("float64", NUMBER),
            ("complex64", NUMBER),
            ("complex128", NUMBER),
            ("any", INTERFACE),
            ("comparable", INTERFACE),
            ("error", INTERFACE),
        ] {
            let typ = result.add_type(Type::Basic(flag));
            let symbol = result.add_builtin(Kind::Type, typ, 0);
            result.bindings.bind(name, symbol);
        }
        let string = result.string.default;
        let error_method = result.add_type(Type::Signature {
            params: Vec::new(),
            results: vec![string],
            generics: Vec::new(),
            variadic: false,
        });
        let error_method = result.add_builtin(Kind::Method, error_method, 0);
        let error_type = result.add_type(Type::Interface(HashMap::from([("Error", error_method)])));
        if let Some(symbol) = result.bindings.lookup("error") {
            result.symbols[symbol].typ = error_type;
        }
        for name in [
            "append", "cap", "clear", "close", "complex", "copy", "delete", "imag", "len", "make",
            "max", "min", "new", "panic", "print", "println", "real", "recover",
        ] {
            let symbol = result.add_builtin(Kind::Function, 0, 0);
            result.bindings.bind(name, symbol);
        }
        for (name, flag) in [
            ("true", BOOL),
            ("false", BOOL),
            ("nil", 0),
            ("iota", NUMBER),
        ] {
            let typ = match flag {
                BOOL => result.boolean.untyped,
                NUMBER => result.number.untyped,
                _ => result.add_type(Type::Untyped(flag)),
            };
            let symbol = result.add_builtin(Kind::Variable, typ, READONLY);
            result.bindings.bind(name, symbol);
        }
        // Package scope starts after the universe bindings.
        result.bindings.enter();
        result
    }

    fn add_type(&mut self, typ: Type<'a>) -> TypeId {
        let id = self.types.len();
        self.types.push(typ);
        id
    }

    fn add_symbol(&mut self, kind: Kind, typ: TypeId, modifiers: u32) -> SymbolId {
        let id = self.symbols.len();
        self.symbols.push(Symbol {
            reference: None,
            kind,
            typ,
            modifiers,
            builtin: false,
        });
        id
    }

    fn add_builtin(&mut self, kind: Kind, typ: TypeId, modifiers: u32) -> SymbolId {
        let id = self.add_symbol(kind, typ, modifiers);
        self.symbols[id].builtin = true;
        id
    }

    fn mark(&mut self, name: Name<'a>, symbol: SymbolId, modifiers: u32) {
        if modifiers == 0
            && self
                .occurrences
                .get(name.id)
                .is_some_and(|o| o.modifiers & DEFINITION != 0)
        {
            return;
        }
        self.occurrences.record(name.id, symbol, None, modifiers);
    }

    fn declared_symbol(&self, name: Name<'a>) -> SymbolId {
        self.occurrences
            .get(name.id)
            .expect("recorded declaration")
            .symbol
    }

    fn define(
        &mut self,
        name: Name<'a>,
        kind: Kind,
        typ: TypeId,
        modifiers: u32,
        mark_shadowing: bool,
    ) -> SymbolId {
        let id = self.add_symbol(kind, typ, modifiers);
        let was_visible = self.bindings.bind(name.name, id);
        let shadow = if mark_shadowing && was_visible {
            SHADOWING
        } else {
            0
        };
        self.mark(name, id, DEFINITION | shadow);
        id
    }

    fn mark_fallback(&mut self, id: usize, kind: Kind, modifiers: u32) {
        self.fallback[id] = Some(Classification {
            kind,
            modifiers,
            builtin: false,
        });
    }

    fn use_ident(&mut self, name: Name<'a>, fallback: Kind) -> TypeId {
        let Some(id) = self.bindings.lookup(name.name) else {
            self.mark_fallback(name.id, fallback, 0);
            return 0;
        };
        self.mark(name, id, 0);
        // All uses share one indirection so forward references follow the
        // final binding even when the declaration has no type yet.
        if let Some(reference) = self.symbols[id].reference {
            return reference;
        }
        let reference = self.add_type(Type::Symbol(id));
        self.symbols[id].reference = Some(reference);
        reference
    }

    fn import(
        &mut self,
        alias: Option<Name<'a>>,
        token_id: usize,
        literal: &str,
        known: Option<(&'static str, TypeId)>,
    ) {
        let mut implicit_name = None;
        if let Some(name) = alias {
            if name.name == "." {
                if let Some((_, typ)) = known
                    && let Type::Namespace(members) = &self.types[typ]
                {
                    let members: Vec<_> = members.iter().map(|(&name, &id)| (name, id)).collect();
                    for (name, id) in members {
                        self.bindings.bind(name, id);
                    }
                }
            } else if name.name != "_" {
                let symbol = self.add_symbol(Kind::Namespace, known.map_or(0, |(_, typ)| typ), 0);
                self.bindings.bind(name.name, symbol);
                self.mark(name, symbol, 0);
            }
        } else if let Some((name, typ)) = known {
            let symbol = self.add_symbol(Kind::Namespace, typ, 0);
            self.bindings.bind(name, symbol);
            implicit_name = literal.rfind(name).map(|start| start..start + name.len());
        }
        self.strings
            .insert(token_id, StringRole::Import(implicit_name));
    }

    fn standard_package(&mut self, path: &str) -> Option<(&'static str, TypeId)> {
        // Selected declarations from Go 1.27.3 src/fmt/print.go and errors.go.
        // This explicit catalog does not infer package names from import paths.
        if path != "fmt" {
            return None;
        }
        let string = self.string.default;
        let number = self.number.default;
        let interface = self.add_type(Type::Basic(INTERFACE));
        let error = self
            .bindings
            .lookup("error")
            .map_or(interface, |id| self.symbols[id].typ);
        let any_slice = self.add_type(Type::Slice(interface));
        let mut members = HashMap::new();
        for name in [
            "Print", "Println", "Printf", "Sprint", "Sprintln", "Sprintf", "Errorf",
        ] {
            let formatted = matches!(name, "Printf" | "Sprintf" | "Errorf");
            let params = if formatted {
                vec![string, any_slice]
            } else {
                vec![any_slice]
            };
            let results = match name {
                "Sprint" | "Sprintln" | "Sprintf" => vec![string],
                "Errorf" => vec![error],
                _ => vec![number, error],
            };
            let typ = self.add_type(Type::Signature {
                params,
                results,
                generics: Vec::new(),
                variadic: true,
            });
            let id = self.add_symbol(Kind::Function, typ, 0);
            members.insert(name, id);
        }
        let typ = self.add_type(Type::Namespace(members));
        Some(("fmt", typ))
    }

    fn complete_signature(
        &mut self,
        name: Name<'a>,
        receiver: Option<TypeId>,
        mut params: Vec<TypeId>,
        mut results: Vec<TypeId>,
        generics: Vec<TypeId>,
        variadic: bool,
    ) {
        if let Some(receiver) = receiver {
            let mut receiver = self.base(receiver);
            if let Type::Pointer(inner) = self.types[receiver] {
                receiver = self.base(inner);
            }
            if let Type::Instance { base, arguments } = &self.types[receiver] {
                let base = self.base(*base);
                let arguments = arguments.clone();
                if let Type::Named {
                    params: owner_params,
                    ..
                } = &self.types[base]
                {
                    let substitutions = arguments
                        .into_iter()
                        .map(|arg| self.base(arg))
                        .zip(owner_params.iter().copied())
                        .collect();
                    params = params
                        .into_iter()
                        .map(|t| self.substitute(t, &substitutions))
                        .collect();
                    results = results
                        .into_iter()
                        .map(|t| self.substitute(t, &substitutions))
                        .collect();
                }
            }
        }
        let typ = self.add_type(Type::Signature {
            params,
            results,
            generics,
            variadic,
        });
        let symbol = self.declared_symbol(name);
        self.symbols[symbol].typ = typ;
        if let Some(receiver) = receiver {
            let receiver = self.receiver_owner(receiver);
            self.methods
                .entry(receiver)
                .or_default()
                .insert(name.name, symbol);
        }
    }

    fn default_type(&mut self, typ: TypeId) -> TypeId {
        match self.types[self.base(typ)] {
            Type::Untyped(NUMBER) => self.number.default,
            Type::Untyped(STRING) => self.string.default,
            Type::Untyped(BOOL) => self.boolean.default,
            Type::Untyped(flag) => self.add_type(Type::Basic(flag)),
            _ => typ,
        }
    }

    fn base(&self, mut typ: TypeId) -> TypeId {
        let mut remaining = self.types.len();
        while remaining > 0 {
            typ = match &self.types[typ] {
                Type::Symbol(id) => self.symbols[*id].typ,
                _ => return typ,
            };
            remaining -= 1;
        }
        0
    }

    fn underlying_step(&self, typ: TypeId) -> Option<TypeId> {
        match self.types[typ] {
            Type::Symbol(symbol) => Some(self.symbols[symbol].typ),
            Type::Named { underlying, .. } => Some(underlying),
            Type::Instance { base, .. } => Some(base),
            _ => None,
        }
    }

    fn underlying(&self, mut typ: TypeId) -> TypeId {
        for _ in 0..self.types.len() {
            let Some(next) = self.underlying_step(typ) else {
                return typ;
            };
            typ = next;
        }
        0
    }

    fn receiver_owner(&self, typ: TypeId) -> TypeId {
        let typ = self.base(typ);
        match &self.types[typ] {
            Type::Pointer(t) => self.receiver_owner(*t),
            Type::Instance { base, .. } => self.receiver_owner(*base),
            _ => typ,
        }
    }

    fn operation(&mut self, op: Operator, left: TypeId, right: Option<TypeId>) -> TypeId {
        match op {
            Operator::Equal
            | Operator::NotEqual
            | Operator::Less
            | Operator::Greater
            | Operator::LessEqual
            | Operator::GreaterEqual => self.boolean.untyped,
            Operator::And if right.is_none() => self.add_type(Type::Pointer(left)),
            Operator::Arrow if right.is_none() => self.element_type(left),
            _ => {
                if left == 0 {
                    right.unwrap_or(0)
                } else {
                    left
                }
            }
        }
    }

    fn call_result(
        &mut self,
        function: TypeId,
        name: Option<&str>,
        first: TypeId,
        args: impl IntoIterator<Item = TypeId>,
        string_argument: impl FnOnce(usize) -> Option<(usize, &'a str)>,
    ) -> TypeId {
        let base = self.base(function);
        if let Some(name) = name
            && let Type::Symbol(id) = self.types[function]
            && self.symbols[id].builtin
        {
            return match name {
                "new" => self.add_type(Type::Pointer(first)),
                "make" | "append" => first,
                "len" | "cap" | "copy" => self.number.default,
                "complex" | "real" | "imag" | "min" | "max" => self.default_type(first),
                "recover" => self.add_type(Type::Basic(INTERFACE)),
                _ => 0,
            };
        }
        let signature = match self.types[base] {
            Type::Signature { .. } => base,
            Type::Instance { base, .. } => self.base(base),
            Type::Named { .. } => return function,
            _ => return 0,
        };
        let Type::Signature {
            params,
            results,
            generics,
            variadic,
        } = &self.types[signature]
        else {
            return function;
        };
        if *variadic
            && let Some(index) = params.len().checked_sub(2)
            && let Some((token_id, literal)) = string_argument(index)
            && let Some(ranges) = crate::format::ranges(literal)
        {
            self.strings.insert(token_id, StringRole::Format(ranges));
        }
        if generics.is_empty() {
            return match results.as_slice() {
                [result] => *result,
                _ => self.add_type(Type::Tuple(results.clone())),
            };
        }

        let mut results = results.clone();
        let substitutions = if let Type::Instance { arguments, .. } = &self.types[base] {
            generics
                .iter()
                .copied()
                .zip(arguments.iter().copied())
                .collect()
        } else {
            let generics: HashSet<_> = generics.iter().copied().collect();
            let mut inferred = HashMap::new();
            for (&param, arg) in params.iter().zip(args) {
                let param = self.base(param);
                if generics.contains(&param) {
                    inferred.insert(param, arg);
                }
            }
            for arg in inferred.values_mut() {
                *arg = self.default_type(*arg);
            }
            inferred
        };
        for result in &mut results {
            *result = self.substitute(*result, &substitutions);
        }
        match results.as_slice() {
            [result] => *result,
            _ => self.add_type(Type::Tuple(results)),
        }
    }

    fn element_type(&self, typ: TypeId) -> TypeId {
        match self.types[self.underlying(typ)] {
            Type::Array(t) | Type::Slice(t) | Type::Channel(t) | Type::Map(_, t) => t,
            _ => 0,
        }
    }

    fn substitute(&mut self, typ: TypeId, substitutions: &HashMap<TypeId, TypeId>) -> TypeId {
        substitution::apply(&mut self.types, &self.symbols, typ, substitutions)
    }

    fn range_types(&mut self, typ: TypeId) -> (TypeId, TypeId) {
        let base = self.underlying(typ);
        let numeric = self.number.default;
        match self.types[base] {
            Type::Map(k, v) => (k, v),
            Type::Channel(t) => (t, 0),
            Type::Array(t) | Type::Slice(t) => (numeric, t),
            Type::Basic(STRING) | Type::Untyped(STRING) => (numeric, numeric),
            _ => (self.default_type(typ), 0),
        }
    }

    // Once bindings are final, modifiers and documentation links can share
    // the same underlying type for every path through named types and aliases.
    fn underlying_types(&self) -> Vec<TypeId> {
        const UNRESOLVED: TypeId = usize::MAX;
        let mut resolved = vec![UNRESOLVED; self.types.len()];
        let mut path = Vec::new();
        for id in 0..self.types.len() {
            let mut current = id;
            while resolved[current] == UNRESOLVED {
                let Some(next) = self.underlying_step(current) else {
                    resolved[current] = current;
                    break;
                };
                // Revisiting a pending path resolves a cycle to the unknown type.
                resolved[current] = 0;
                path.push(current);
                current = next;
            }
            for id in path.drain(..) {
                resolved[id] = resolved[current];
            }
        }
        resolved
    }

    fn finish(self, source: &str, tokens: &[Token]) -> Facts {
        let underlying = self.underlying_types();
        let flags = |typ: TypeId| match self.types[underlying[typ]] {
            Type::Basic(flags) => flags,
            Type::Untyped(NUMBER) => NUMBER,
            Type::Pointer(_) => POINTER,
            Type::Array(_) => ARRAY,
            Type::Slice(_) => SLICE,
            Type::Map(_, _) => MAP,
            Type::Channel(_) => CHAN,
            Type::Struct(_) => STRUCT,
            Type::Interface(_) => INTERFACE,
            Type::Signature { .. } => SIGNATURE,
            _ => 0,
        };
        let classifications: Vec<_> = self
            .symbols
            .iter()
            .map(|symbol| Classification {
                kind: symbol.kind,
                modifiers: symbol.modifiers | flags(symbol.typ),
                builtin: symbol.builtin,
            })
            .collect();
        let doc_links = self.doc_links(source, tokens, &underlying, &classifications);
        let mut marks = self.fallback;
        // A syntax-specific fallback takes precedence over the binding.
        for occurrence in self.occurrences.entries {
            let slot = &mut marks[occurrence.token as usize];
            if slot.is_some() {
                continue;
            }
            let mut classification = classifications[occurrence.symbol];
            if let Some(typ) = occurrence.typ {
                classification.modifiers = self.symbols[occurrence.symbol].modifiers | flags(typ);
            }
            classification.modifiers |= occurrence.modifiers;
            *slot = Some(classification);
        }
        Facts {
            marks,
            doc_links,
            strings: self.strings,
            operators: self.operators,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token_id(output: &lumink_parser_go::Output, byte: usize) -> usize {
        output
            .tokens
            .binary_search_by_key(&(byte as u32), |t| t.span.start)
            .unwrap()
    }

    fn facts(source: &str) -> Facts {
        let output = parsed(source);
        analyze_events(source, &output)
    }

    fn parsed(source: &str) -> lumink_parser_go::Output {
        let options = lumink_parser_go::ParseOptions { reductions: true };
        let output = lumink_parser_go::collect(source, options).unwrap();
        assert!(output.error.is_none());
        output
    }

    #[test]
    fn repeated_literals_share_type_nodes_and_keep_named_types_distinct() {
        let node_count = |items: &str| {
            let source =
                format!("package p\ntype A int\ntype B int\nvar values = []any{{{items}}}");
            let output = parsed(&source);
            let analysis = events::reduce(&source, &output);
            let named = |name| analysis.symbols[analysis.bindings.lookup(name).unwrap()].typ;
            assert_ne!(named("A"), named("B"));
            analysis.types.len()
        };
        let items = r#"1, "text", 1 < 2, "#;
        assert_eq!(node_count(items), node_count(&items.repeat(512)));
    }

    #[test]
    fn leaving_nested_scopes_restores_parameters_and_builtins() {
        // The parser accepts duplicate declarations while a file is being edited.
        let source = r#"package p
func f(len int) {
    {
        var len string
        var len bool
        _ = len
    }
    _ = len
}
func size(s string) int { return len(s) }"#;
        let output = parsed(source);
        let facts = analyze_events(source, &output);
        let uses: Vec<_> = source
            .match_indices("len")
            .map(|(pos, _)| facts.marks[token_id(&output, pos)].unwrap())
            .filter(|mark| mark.modifiers & DEFINITION == 0)
            .map(|mark| (mark.modifiers, mark.builtin))
            .collect();
        assert_eq!(uses, [(BOOL, false), (NUMBER, false), (0, true)]);
    }

    #[test]
    fn references_follow_their_own_declaration_across_forward_uses_and_shadowing() {
        let source = r#"package p
var first = value
var second = value
var value int
func f(value string) {
    a, b := value, value
    _, _ = a, b
}"#;
        let output = parsed(source);
        let analysis = events::reduce(source, &output);
        let reference = |name: &str| {
            let symbol = analysis
                .occurrences
                .get(token_id(&output, source.find(name).unwrap()))
                .unwrap()
                .symbol;
            analysis.symbols[symbol].typ
        };
        let outer = reference("first");
        let inner = reference("a, b");
        assert_eq!(outer, reference("second"));
        assert_eq!(inner, reference("b :="));
        assert!(matches!(
            analysis.types[analysis.base(outer)],
            Type::Basic(NUMBER)
        ));
        assert!(matches!(
            analysis.types[analysis.base(inner)],
            Type::Basic(STRING)
        ));
    }

    #[test]
    fn documentation_resolves_only_referenced_segments_in_source_order() {
        let source = r#"package p
import f "fmt"
type Record struct {
    Value int // 见 [*Alias.Value]
}
type Alias Record
func (Alias) Read() {}
// [Record]: https://example.com
//go:embed [Record]
var data string
/* [Record] [Alias.Read] [f.Printf]
[Missing.Value] [Record.
Value] [Alias.Value] */
"#;
        let facts = facts(source);
        let links: Vec<_> = facts
            .doc_links
            .iter()
            .map(|mark| {
                (
                    &source[mark.start..mark.end],
                    LEGEND.token_types[mark.classification.kind as usize],
                )
            })
            .collect();
        assert_eq!(
            links,
            [
                ("Alias", "type"),
                ("Value", "property"),
                ("Record", "type"),
                ("Alias", "type"),
                ("Read", "method"),
                ("f", "namespace"),
                ("Printf", "function"),
                ("Alias", "type"),
                ("Value", "property"),
            ]
        );
    }

    #[test]
    fn selectors_resolve_direct_and_promoted_fields_independently() {
        let source = r#"package p
type Base struct { Value int }
type Left struct { Base }
type Right struct { Base }
type Both struct { Left; Right }
type Direct struct { Left; Right; Value bool }
type Node struct { *Node; Base }
func f(l Left, b Both, d Direct, n Node) {
    _ = l.Value
    _ = b.Value
    _ = d.Value
    _ = n.Missing
    _ = n.Value
    _ = l.Value
}"#;
        let output = parsed(source);
        let facts = analyze_events(source, &output);
        let fields: Vec<_> = source
            .match_indices(".Value")
            .map(|(pos, _)| facts.marks[token_id(&output, pos + 1)].unwrap())
            .map(|mark| (mark.kind, mark.modifiers))
            .collect();
        assert_eq!(
            fields,
            [
                (Kind::Property, NUMBER),
                (Kind::Variable, 0),
                (Kind::Property, BOOL),
                (Kind::Property, NUMBER),
                (Kind::Property, NUMBER),
            ]
        );
    }

    #[test]
    fn cyclic_type_names_resolve_to_unknown_without_hiding_valid_links() {
        let source = "package p\ntype A B\ntype B A\nvar v A\n// [A.Missing] [B]\n";
        let output = parsed(source);
        let facts = analyze_events(source, &output);
        assert_eq!(
            facts.marks[token_id(&output, source.find("v A").unwrap())]
                .unwrap()
                .modifiers,
            DEFINITION | STATIC
        );
        assert_eq!(facts.doc_links.len(), 1);
        let link = &facts.doc_links[0];
        assert_eq!(&source[link.start..link.end], "B");
    }

    #[test]
    fn range_clauses_omit_assignment_operators_but_keep_body_operators() {
        let source = "package p
func f(xs []int) {
    var v int
    for _, v = range xs { v += 1 }
    for i := range xs { v = i }
}";
        let output = parsed(source);
        let facts = analyze_events(source, &output);
        let operators: Vec<_> = output
            .tokens
            .iter()
            .enumerate()
            .filter(|(id, _)| facts.operators[*id])
            .map(|(_, token)| lumink_parser_go::span_text(source, token.span))
            .collect();
        assert_eq!(operators, ["+=", "="]);
    }

    #[test]
    fn ordinary_and_generic_calls_preserve_tuple_result_types() {
        let source = r#"package p
func pair() (int, string) { return 1, "" }
func swap[T, U any](a T, b U) (U, T) { return b, a }
func use() {
    n1, s1 := pair()
    s2, n2 := swap(n1, s1)
    s3, n3 := swap[int, string](n1, s1)
    _, _, _, _ = s2, n2, s3, n3
}"#;
        let output = parsed(source);
        let facts = analyze_events(source, &output);
        for (name, flag) in [
            ("n1", NUMBER),
            ("s1", STRING),
            ("s2", STRING),
            ("n2", NUMBER),
            ("s3", STRING),
            ("n3", NUMBER),
        ] {
            let mark = facts.marks[token_id(&output, source.find(name).unwrap())].unwrap();
            assert_eq!(mark.modifiers, DEFINITION | flag, "{name}");
        }
    }
}
