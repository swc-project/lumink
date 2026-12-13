//! Declaration identities and shallow type constructors, following gopls v0.24.0.
//!
//! This is a single-file scope analysis, not an assignability checker. Types
//! retain only the constructors, local members and results needed to classify
//! occurrences. No filesystem or language server is used during collection.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use gosyn::TokenSpan;
use gosyn::ast::{self, Expression as E, Statement as S};
use gosyn::token::{LitKind, Operator, TokenKind};
use lumink_core::Legend;

use crate::context::TypeContext;

mod docs;
mod members;
mod substitution;
mod tokens;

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

#[derive(Default)]
struct LexicalScope<'a> {
    names: Scope<'a>,
    shadow_start: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    Namespace = 0,
    Type = 1,
    TypeParameter = 2,
    Parameter = 3,
    Property = 4,
    Variable = 5,
    Function = 6,
    Method = 7,
    Label = 14,
}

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

struct Symbol {
    reference: Option<TypeId>,
    kind: Kind,
    typ: TypeId,
    modifiers: u32,
    builtin: bool,
}

struct Occurrence {
    symbol: SymbolId,
    typ: Option<TypeId>,
    modifiers: u32,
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
}

impl TokenFacts<'_> {
    pub(super) fn builtin(self) -> Option<Kind> {
        self.name.filter(|mark| mark.builtin).map(|mark| mark.kind)
    }

    pub(super) fn is_import(self) -> bool {
        matches!(self.string, Some(StringRole::Import(_)))
    }
}

#[derive(Default)]
pub(super) struct Facts {
    marks: HashMap<usize, Classification>,
    doc_links: Vec<docs::Mark>,
    strings: HashMap<usize, StringRole>,
    operators: HashSet<usize>,
}

impl Facts {
    #[inline(always)]
    pub(super) fn for_token(&self, token: &TokenSpan) -> TokenFacts<'_> {
        let mut facts = TokenFacts::default();
        match token.kind {
            TokenKind::Literal(LitKind::Ident) => facts.name = self.marks.get(&token.start),
            TokenKind::Literal(LitKind::String) => facts.string = self.strings.get(&token.start),
            _ => {}
        }
        facts
    }

    // Read-only declaration queries shared by both output projections. Keep
    // lookup on the original fact index instead of materializing filtered sets.
    pub(super) fn is_builtin(&self, position: usize) -> bool {
        self.marks.get(&position).is_some_and(|mark| mark.builtin)
    }

    pub(super) fn is_type(&self, position: usize) -> bool {
        self.marks
            .get(&position)
            .is_some_and(|mark| matches!(mark.kind, Kind::Type | Kind::TypeParameter))
    }
}

pub(super) fn analyze(
    file: &ast::File,
    source: &str,
    tokens: &[TokenSpan],
) -> (Facts, TypeContext) {
    let mut analysis = Analysis::new();
    analysis.file(file);
    analysis.finish(source, tokens)
}

struct Analysis<'a> {
    type_context: TypeContext,
    scopes: Vec<LexicalScope<'a>>,
    bindings: Scope<'a>,
    shadowed: Vec<(&'a str, SymbolId)>,
    symbols: Vec<Symbol>,
    types: Vec<Type<'a>>,
    occurrences: HashMap<usize, Occurrence>,
    fallback: HashMap<usize, Classification>,
    methods: HashMap<TypeId, Scope<'a>>,
    embedded: HashMap<TypeId, Vec<TypeId>>,
    signatures: HashMap<usize, Scope<'a>>,
    labels: Vec<Scope<'a>>,
    strings: HashMap<usize, StringRole>,
    operators: HashSet<usize>,
}

impl<'a> Analysis<'a> {
    fn new() -> Self {
        let mut result = Self {
            type_context: TypeContext::default(),
            scopes: vec![LexicalScope::default()],
            bindings: HashMap::new(),
            shadowed: Vec::new(),
            symbols: Vec::new(),
            types: vec![Type::Unknown],
            occurrences: HashMap::new(),
            fallback: HashMap::new(),
            methods: HashMap::new(),
            embedded: HashMap::new(),
            signatures: HashMap::new(),
            labels: Vec::new(),
            strings: HashMap::new(),
            operators: HashSet::new(),
        };
        // The universe scope is never popped, so predeclared names only
        // need an entry in the visible bindings.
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
            result.bindings.insert(name, symbol);
        }
        let string = result.add_type(Type::Basic(STRING));
        let error_method = result.add_type(Type::Signature {
            params: Vec::new(),
            results: vec![string],
            generics: Vec::new(),
            variadic: false,
        });
        let error_method = result.add_builtin(Kind::Method, error_method, 0);
        let error_type = result.add_type(Type::Interface(HashMap::from([("Error", error_method)])));
        if let Some(symbol) = result.lookup("error") {
            result.symbols[symbol].typ = error_type;
        }
        for name in [
            "append", "cap", "clear", "close", "complex", "copy", "delete", "imag", "len", "make",
            "max", "min", "new", "panic", "print", "println", "real", "recover",
        ] {
            let symbol = result.add_builtin(Kind::Function, 0, 0);
            result.bindings.insert(name, symbol);
        }
        for (name, flag) in [
            ("true", BOOL),
            ("false", BOOL),
            ("nil", 0),
            ("iota", NUMBER),
        ] {
            let typ = result.add_type(Type::Untyped(flag));
            let symbol = result.add_builtin(Kind::Variable, typ, READONLY);
            result.bindings.insert(name, symbol);
        }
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

    /// Return whether the name was visible before this declaration.
    fn bind(&mut self, name: &'a str, id: SymbolId) -> bool {
        if name == "_" {
            return false;
        }
        let scope = self
            .scopes
            .last_mut()
            .expect("the package scope remains present");
        let previous = self.bindings.insert(name, id);
        // A redeclaration in this scope must still restore the outer binding.
        if scope.names.insert(name, id).is_none()
            && let Some(outer) = previous
        {
            self.shadowed.push((name, outer));
        }
        previous.is_some()
    }

    fn lookup(&self, name: &str) -> Option<SymbolId> {
        self.bindings.get(name).copied()
    }

    fn enter(&mut self, names: Scope<'a>) {
        let shadow_start = self.shadowed.len();
        for (&name, &id) in &names {
            if let Some(outer) = self.bindings.insert(name, id) {
                self.shadowed.push((name, outer));
            }
        }
        self.scopes.push(LexicalScope {
            names,
            shadow_start,
        });
    }

    fn leave(&mut self) -> Scope<'a> {
        let scope = self.scopes.pop().expect("a matching scope was entered");
        for name in scope.names.keys() {
            self.bindings.remove(name);
        }
        self.bindings
            .extend(self.shadowed.drain(scope.shadow_start..));
        scope.names
    }

    fn mark(&mut self, name: &ast::Ident, symbol: SymbolId, modifiers: u32) {
        if modifiers == 0
            && self
                .occurrences
                .get(&name.pos)
                .is_some_and(|o| o.modifiers & DEFINITION != 0)
        {
            return;
        }
        self.occurrences.insert(
            name.pos,
            Occurrence {
                symbol,
                typ: None,
                modifiers,
            },
        );
    }

    fn define(
        &mut self,
        name: &'a ast::Ident,
        kind: Kind,
        typ: TypeId,
        modifiers: u32,
        mark_shadowing: bool,
    ) -> SymbolId {
        let id = self.add_symbol(kind, typ, modifiers);
        let was_visible = self.bind(&name.name, id);
        let shadow = if mark_shadowing && was_visible {
            SHADOWING
        } else {
            0
        };
        self.mark(name, id, DEFINITION | shadow);
        id
    }

    fn mark_fallback(&mut self, position: usize, kind: Kind, modifiers: u32) {
        self.fallback.insert(
            position,
            Classification {
                kind,
                modifiers,
                builtin: false,
            },
        );
    }

    fn use_ident(&mut self, name: &'a ast::Ident, fallback: Kind) -> TypeId {
        let Some(id) = self.lookup(&name.name) else {
            self.mark_fallback(name.pos, fallback, 0);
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

    fn file(&mut self, file: &'a ast::File) {
        self.mark_fallback(file.pkg_name.pos, Kind::Namespace, 0);
        // Package names are in scope throughout the package, including forward
        // references and mutually recursive function bodies.
        for decl in &file.decl {
            match decl {
                ast::Declaration::Function(f) => {
                    if f.recv.is_some() {
                        let id = self.add_symbol(Kind::Method, 0, 0);
                        self.mark(&f.name, id, DEFINITION);
                    } else {
                        self.define(&f.name, Kind::Function, 0, 0, true);
                    }
                }
                ast::Declaration::Type(group) => {
                    for spec in &group.specs {
                        let typ = self.add_type(Type::Named {
                            underlying: 0,
                            params: Vec::new(),
                        });
                        self.define(&spec.name, Kind::Type, typ, 0, true);
                    }
                }
                ast::Declaration::Variable(group) => {
                    for spec in &group.specs {
                        for name in &spec.name {
                            self.define(name, Kind::Variable, 0, STATIC, true);
                        }
                    }
                }
                ast::Declaration::Const(group) => {
                    for spec in &group.specs {
                        for name in &spec.name {
                            self.define(name, Kind::Variable, 0, READONLY, true);
                        }
                    }
                }
            }
        }
        self.enter(HashMap::new());
        for import in &file.imports {
            let literal = &import.path.value;
            let known = self.standard_package(literal.trim_matches(['"', '`']));
            let mut implicit_name = None;
            if let Some(name) = &import.name {
                if name.name == "." {
                    if let Some((_, typ)) = known
                        && let Type::Namespace(members) = &self.types[typ]
                    {
                        let members: Vec<_> =
                            members.iter().map(|(&name, &id)| (name, id)).collect();
                        for (name, id) in members {
                            self.bind(name, id);
                        }
                    }
                } else if name.name != "_" {
                    let symbol =
                        self.add_symbol(Kind::Namespace, known.map_or(0, |(_, typ)| typ), 0);
                    self.bind(&name.name, symbol);
                    self.mark(name, symbol, 0);
                }
            } else if let Some((name, typ)) = known {
                let symbol = self.add_symbol(Kind::Namespace, typ, 0);
                self.bind(name, symbol);
                implicit_name = literal.rfind(name).map(|start| start..start + name.len());
            }
            self.strings
                .insert(import.path.pos, StringRole::Import(implicit_name));
        }
        for decl in &file.decl {
            if let ast::Declaration::Type(group) = decl {
                for spec in &group.specs {
                    self.type_spec(spec, true);
                }
            }
        }
        for decl in &file.decl {
            if let ast::Declaration::Function(f) = decl {
                self.function_signature(f);
            }
        }
        for decl in &file.decl {
            match decl {
                ast::Declaration::Variable(group) => {
                    for spec in &group.specs {
                        self.values(&spec.name, spec.typ.as_ref(), &spec.values, false, true);
                    }
                }
                ast::Declaration::Const(group) => {
                    let mut inherited = 0;
                    for spec in &group.specs {
                        let current =
                            self.values(&spec.name, spec.typ.as_ref(), &spec.values, true, true);
                        if !spec.values.is_empty() {
                            inherited = current.unwrap_or(0);
                        }
                        if spec.values.is_empty() {
                            for name in &spec.name {
                                if let Some(id) = self.occurrences.get(&name.pos).map(|o| o.symbol)
                                {
                                    self.symbols[id].typ = inherited;
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        for decl in &file.decl {
            if let ast::Declaration::Function(f) = decl
                && let Some(body) = &f.body
            {
                let scope = self.signatures.remove(&f.name.pos).unwrap_or_default();
                self.enter(scope);
                self.function_body(body);
                self.leave();
            }
        }
    }

    fn type_spec(&mut self, spec: &'a ast::TypeSpec, package: bool) {
        let symbol = if package {
            self.occurrences[&spec.name.pos].symbol
        } else {
            let typ = self.add_type(Type::Named {
                underlying: 0,
                params: Vec::new(),
            });
            self.define(&spec.name, Kind::Type, typ, 0, true)
        };
        self.enter(HashMap::new());
        let params = self.type_parameters(&spec.params);
        let underlying = self.type_expr(&spec.typ);
        let typ = self.symbols[symbol].typ;
        self.types[typ] = Type::Named { underlying, params };
        self.leave();
    }

    fn standard_package(&mut self, path: &str) -> Option<(&'static str, TypeId)> {
        // Selected declarations from Go 1.27.3 src/fmt/print.go and errors.go.
        // This explicit catalog does not infer package names from import paths.
        if path != "fmt" {
            return None;
        }
        let string = self.add_type(Type::Basic(STRING));
        let number = self.add_type(Type::Basic(NUMBER));
        let interface = self.add_type(Type::Basic(INTERFACE));
        let error = self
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

    fn type_parameters(&mut self, fields: &'a ast::FieldList) -> Vec<TypeId> {
        let mut params = Vec::new();
        for field in &fields.list {
            for name in &field.name {
                let typ = self.add_type(Type::Parameter);
                self.define(name, Kind::TypeParameter, typ, 0, true);
                params.push(typ);
            }
        }
        for field in &fields.list {
            self.type_expr(&field.typ);
        }
        params
    }

    fn function_signature(&mut self, f: &'a ast::FuncDecl) {
        self.enter(HashMap::new());
        if let Some(recv) = &f.recv {
            for field in &recv.list {
                self.receiver_parameters(&field.typ);
            }
        }
        let generics = self.type_parameters(&f.typ.typ_params);
        let (receiver, mut params, mut results) =
            self.signature_fields(f.recv.as_ref(), &f.typ, true);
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
            variadic: is_variadic(&f.typ),
        });
        let symbol = self.occurrences[&f.name.pos].symbol;
        self.symbols[symbol].typ = typ;
        if let Some(receiver) = receiver {
            let receiver = self.receiver_owner(receiver);
            self.methods
                .entry(receiver)
                .or_default()
                .insert(&f.name.name, symbol);
        }
        let scope = self.leave();
        self.signatures.insert(f.name.pos, scope);
    }

    fn receiver_parameters(&mut self, expr: &'a E) {
        match expr {
            E::Star(x) => self.receiver_parameters(&x.right),
            E::TypePointer(x) => self.receiver_parameters(&x.typ),
            E::Paren(x) => self.receiver_parameters(&x.expr),
            E::Index(x) => self.receiver_parameter(&x.index),
            E::IndexList(x) => {
                for arg in &x.indices {
                    self.receiver_parameter(arg);
                }
            }
            _ => {}
        }
    }

    fn receiver_parameter(&mut self, expr: &'a E) {
        if let E::Ident(name) = expr {
            let typ = self.add_type(Type::Parameter);
            self.define(name, Kind::TypeParameter, typ, 0, true);
        }
    }

    fn bind_fields(
        &mut self,
        fields: &'a [ast::Field],
        field_types: Vec<TypeId>,
        kind: Kind,
        shadow: bool,
    ) -> Vec<TypeId> {
        let mut types = Vec::new();
        for (field, typ) in fields.iter().zip(field_types) {
            if field.name.is_empty() {
                types.push(typ);
            }
            for name in &field.name {
                self.define(name, kind, typ, 0, shadow);
                types.push(typ);
            }
        }
        types
    }

    fn signature_fields(
        &mut self,
        receiver: Option<&'a ast::FieldList>,
        f: &'a ast::FuncType,
        shadow: bool,
    ) -> (Option<TypeId>, Vec<TypeId>, Vec<TypeId>) {
        // Receiver, parameter and result names start at the function body, so
        // none can hide a type used elsewhere in the same signature.
        let receiver_fields = receiver.map_or(&[][..], |r| r.list.as_slice());
        let receiver_types = receiver_fields
            .iter()
            .map(|field| self.type_expr(&field.typ))
            .collect();
        let param_types = f
            .params
            .list
            .iter()
            .map(|field| self.type_expr(&field.typ))
            .collect();
        let result_types = f
            .result
            .list
            .iter()
            .map(|field| self.type_expr(&field.typ))
            .collect();
        let receiver = self
            .bind_fields(receiver_fields, receiver_types, Kind::Parameter, shadow)
            .first()
            .copied();
        let params = self.bind_fields(&f.params.list, param_types, Kind::Parameter, shadow);
        let results = self.bind_fields(&f.result.list, result_types, Kind::Variable, shadow);
        (receiver, params, results)
    }

    fn type_expr(&mut self, expr: &'a E) -> TypeId {
        match expr {
            E::Ident(name) => self.use_ident(name, Kind::Type),
            E::Paren(x) => self.type_expr(&x.expr),
            E::TypePointer(x) => {
                self.operators.insert(x.pos);
                let t = self.type_expr(&x.typ);
                self.add_type(Type::Pointer(t))
            }
            E::Star(x) => {
                self.operators.insert(x.pos);
                let t = self.type_expr(&x.right);
                self.add_type(Type::Pointer(t))
            }
            E::TypeArray(x) => {
                self.expr(&x.len);
                let t = self.type_expr(&x.typ);
                self.add_type(Type::Array(t))
            }
            E::TypeSlice(x) => {
                let t = self.type_expr(&x.typ);
                self.add_type(Type::Slice(t))
            }
            E::TypeMap(x) => {
                let k = self.type_expr(&x.key);
                let v = self.type_expr(&x.val);
                self.add_type(Type::Map(k, v))
            }
            E::TypeChannel(x) => {
                if x.dir.is_some() {
                    self.operators.insert(x.pos.1);
                }
                let t = self.type_expr(&x.typ);
                self.add_type(Type::Channel(t))
            }
            E::Ellipsis(x) => {
                self.operators.insert(x.pos);
                let t = x.elt.as_ref().map_or(0, |t| self.type_expr(t));
                self.add_type(Type::Slice(t))
            }
            E::TypeStruct(x) => {
                let mut members = HashMap::new();
                let mut embedded = Vec::new();
                for field in &x.fields {
                    let typ = self.type_expr(&field.typ);
                    for name in &field.name {
                        let id = self.add_symbol(Kind::Property, typ, 0);
                        self.mark(name, id, DEFINITION);
                        members.insert(name.name.as_str(), id);
                    }
                    if field.name.is_empty()
                        && let Some(name) = embedded_ident(&field.typ)
                    {
                        let id = self.add_symbol(Kind::Property, typ, 0);
                        self.mark(name, id, DEFINITION);
                        members.insert(name.name.as_str(), id);
                        embedded.push(typ);
                    }
                }
                let typ = self.add_type(Type::Struct(members));
                self.embedded.insert(typ, embedded);
                typ
            }
            E::TypeInterface(x) => {
                let mut methods = HashMap::new();
                let mut embedded = Vec::new();
                for field in &x.methods.list {
                    let typ = self.type_expr(&field.typ);
                    for name in &field.name {
                        let id = self.add_symbol(Kind::Method, typ, 0);
                        self.mark(name, id, DEFINITION);
                        methods.insert(name.name.as_str(), id);
                    }
                    if field.name.is_empty() {
                        embedded.push(typ);
                    }
                }
                let typ = self.add_type(Type::Interface(methods));
                self.embedded.insert(typ, embedded);
                typ
            }
            E::TypeFunction(f) => {
                self.enter(HashMap::new());
                let generics = self.type_parameters(&f.typ_params);
                let (_, params, results) = self.signature_fields(None, f, false);
                self.leave();
                self.add_type(Type::Signature {
                    params,
                    results,
                    generics,
                    variadic: is_variadic(f),
                })
            }
            E::Index(x) => {
                let base = self.type_expr(&x.left);
                let arg = self.type_expr(&x.index);
                self.add_type(Type::Instance {
                    base,
                    arguments: vec![arg],
                })
            }
            E::IndexList(x) => {
                let base = self.type_expr(&x.left);
                let arguments = x.indices.iter().map(|e| self.type_expr(e)).collect();
                self.add_type(Type::Instance { base, arguments })
            }
            _ => self.expr(expr),
        }
    }

    fn values(
        &mut self,
        names: &'a [ast::Ident],
        annotation: Option<&'a E>,
        values: &'a [E],
        constant: bool,
        package: bool,
    ) -> Option<TypeId> {
        let annotation = annotation.map(|e| self.type_expr(e));
        let mut types: Vec<_> = values.iter().map(|e| self.expr(e)).collect();
        if types.len() == 1
            && let Type::Tuple(tuple) = &self.types[types[0]]
        {
            types = tuple.clone();
        }
        let mut first = None;
        for (i, name) in names.iter().enumerate() {
            let typ = annotation.unwrap_or_else(|| types.get(i).copied().unwrap_or(0));
            let typ = if constant {
                typ
            } else {
                self.default_type(typ)
            };
            first.get_or_insert(typ);
            if package {
                if let Some(occurrence) = self.occurrences.get(&name.pos) {
                    self.symbols[occurrence.symbol].typ = typ;
                }
            } else {
                self.define(
                    name,
                    Kind::Variable,
                    typ,
                    if constant { READONLY } else { 0 },
                    true,
                );
            }
        }
        first
    }

    fn default_type(&mut self, typ: TypeId) -> TypeId {
        let base = self.base(typ);
        if let Type::Untyped(flag) = self.types[base] {
            self.add_type(Type::Basic(flag))
        } else {
            typ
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

    fn expr(&mut self, expr: &'a E) -> TypeId {
        match expr {
            E::Ident(name) => self.use_ident(name, Kind::Variable),
            E::BasicLit(lit) => self.add_type(Type::Untyped(if lit.kind == LitKind::String {
                STRING
            } else {
                NUMBER
            })),
            E::Paren(x) => self.expr(&x.expr),
            E::Selector(x) => {
                let receiver = self.expr(&x.x);
                if let Some((symbol, typ)) = self.member(receiver, &x.sel.name) {
                    self.occurrences.insert(
                        x.sel.pos,
                        Occurrence {
                            symbol,
                            typ: Some(typ),
                            modifiers: 0,
                        },
                    );
                    typ
                } else {
                    self.mark_fallback(x.sel.pos, Kind::Variable, 0);
                    0
                }
            }
            E::Call(call) => self.call(call),
            E::Index(x) => {
                let left = self.expr(&x.left);
                let base = self.base(left);
                if matches!(
                    self.types[base],
                    Type::Named { .. } | Type::Signature { .. }
                ) {
                    let arg = self.type_expr(&x.index);
                    self.add_type(Type::Instance {
                        base: left,
                        arguments: vec![arg],
                    })
                } else {
                    self.expr(&x.index);
                    self.element_type(left)
                }
            }
            E::IndexList(x) => {
                let base = self.expr(&x.left);
                let arguments = x.indices.iter().map(|e| self.type_expr(e)).collect();
                self.add_type(Type::Instance { base, arguments })
            }
            E::Slice(x) => {
                let left = self.expr(&x.left);
                for e in x.index.iter().flatten() {
                    self.expr(e);
                }
                let t = self.underlying(left);
                match self.types[t] {
                    Type::Array(element) => self.add_type(Type::Slice(element)),
                    _ => left,
                }
            }
            E::Star(x) => self.pointer_expression(x.pos, &x.right),
            E::TypePointer(x) => self.pointer_expression(x.pos, &x.typ),
            E::Operation(x) if x.op == Operator::Star && x.y.is_none() => {
                self.pointer_expression(x.pos, &x.x)
            }
            E::Operation(x) => {
                self.operators.insert(x.pos);
                let left = self.expr(&x.x);
                let right = x.y.as_ref().map(|e| self.expr(e));
                match x.op {
                    Operator::Equal
                    | Operator::NotEqual
                    | Operator::Less
                    | Operator::Greater
                    | Operator::LessEqual
                    | Operator::GreaterEqual => self.add_type(Type::Untyped(BOOL)),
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
            E::TypeAssert(x) => {
                self.expr(&x.left);
                x.right.as_ref().map_or(0, |t| self.type_expr(t))
            }
            E::CompositeLit(x) => {
                let t = self.type_expr(&x.typ);
                self.literal(&x.val, t);
                t
            }
            E::FuncLit(f) => {
                self.enter(HashMap::new());
                let generics = self.type_parameters(&f.typ.typ_params);
                let (_, params, results) = self.signature_fields(None, &f.typ, true);
                let typ = self.add_type(Type::Signature {
                    params,
                    results,
                    generics,
                    variadic: is_variadic(&f.typ),
                });
                self.function_body(&f.body);
                self.leave();
                typ
            }
            E::Range(x) => self.expr(&x.right),
            E::List(items) => {
                let ts = items.iter().map(|e| self.expr(e)).collect();
                self.add_type(Type::Tuple(ts))
            }
            E::Ellipsis(_)
            | E::TypeMap(_)
            | E::TypeArray(_)
            | E::TypeSlice(_)
            | E::TypeFunction(_)
            | E::TypeStruct(_)
            | E::TypeChannel(_)
            | E::TypeInterface(_) => self.type_expr(expr),
        }
    }

    fn is_type_expression(&mut self, expression: &E) -> bool {
        let occurrences = &self.occurrences;
        let symbols = &self.symbols;
        self.type_context.is_type(expression, |position| {
            occurrences.get(&position).is_some_and(|occurrence| {
                matches!(
                    symbols[occurrence.symbol].kind,
                    Kind::Type | Kind::TypeParameter
                )
            })
        })
    }

    fn pointer_expression(&mut self, pos: usize, operand: &'a E) -> TypeId {
        self.operators.insert(pos);
        let typ = self.expr(operand);
        if self.is_type_expression(operand) {
            self.add_type(Type::Pointer(typ))
        } else if let Type::Pointer(element) = self.types[self.underlying(typ)] {
            element
        } else {
            0
        }
    }

    fn call(&mut self, call: &'a ast::Call) -> TypeId {
        if let Some(pos) = call.dots {
            self.operators.insert(pos);
        }
        let function = self.expr(&call.func);
        let conversion = self.is_type_expression(&call.func);
        let callee = match call.func.as_ref() {
            E::Ident(name) => Some(name),
            E::Selector(selector) => Some(&selector.sel),
            _ => None,
        };
        if let Some(name) = callee
            && !self.occurrences.contains_key(&name.pos)
        {
            self.mark_fallback(name.pos, Kind::Function, 0);
        }

        let base = self.base(function);
        // All arguments contribute name and operator facts. Only an inferred
        // generic call needs to retain their types beyond the first argument.
        let infer =
            matches!(&self.types[base], Type::Signature { generics, .. } if !generics.is_empty());
        let mut args = Vec::new();
        let mut first = 0;
        for (index, arg) in call.args.iter().enumerate() {
            let typ = self.expr(arg);
            if index == 0 {
                first = typ;
            }
            if infer {
                args.push(typ);
            }
        }
        if conversion {
            return function;
        }
        if let E::Ident(name) = call.func.as_ref()
            && let Type::Symbol(id) = self.types[function]
            && self.symbols[id].builtin
        {
            return match name.name.as_str() {
                "new" => self.add_type(Type::Pointer(first)),
                "make" | "append" => first,
                "len" | "cap" | "copy" => self.add_type(Type::Basic(NUMBER)),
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
            && let Some(E::BasicLit(literal)) = call.args.get(index)
            && literal.kind == LitKind::String
            && let Some(ranges) = crate::format::ranges(&literal.value)
        {
            self.strings.insert(literal.pos, StringRole::Format(ranges));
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

    fn literal(&mut self, value: &'a ast::LiteralValue, typ: TypeId) {
        for item in &value.values {
            if let Some(key) = &item.key {
                if let ast::Element::Expr(E::Ident(name)) = key {
                    if let Some((symbol, typ)) = self.member(typ, &name.name) {
                        self.occurrences.insert(
                            name.pos,
                            Occurrence {
                                symbol,
                                typ: Some(typ),
                                modifiers: 0,
                            },
                        );
                    } else {
                        self.expr_element(key, 0);
                    }
                } else {
                    self.expr_element(key, 0);
                }
            }
            self.expr_element(&item.val, self.element_type(typ));
        }
    }

    fn expr_element(&mut self, e: &'a ast::Element, typ: TypeId) {
        match e {
            ast::Element::Expr(e) => {
                self.expr(e);
            }
            ast::Element::LitValue(v) => self.literal(v, typ),
        }
    }

    fn function_body(&mut self, body: &'a ast::BlockStmt) {
        self.labels.push(HashMap::new());
        self.collect_labels(&body.list);
        for stmt in &body.list {
            self.stmt(stmt);
        }
        self.labels.pop();
    }

    fn collect_labels(&mut self, statements: &'a [S]) {
        for stmt in statements {
            match stmt {
                S::Label(x) => {
                    let id = self.add_symbol(Kind::Label, 0, 0);
                    self.labels
                        .last_mut()
                        .expect("function label scope exists")
                        .insert(&x.name.name, id);
                    self.collect_labels(std::slice::from_ref(&x.stmt));
                }
                S::Block(x) => self.collect_labels(&x.list),
                S::If(x) => {
                    self.collect_labels(&x.body.list);
                    if let Some(s) = &x.else_ {
                        self.collect_labels(std::slice::from_ref(s));
                    }
                }
                S::For(x) => self.collect_labels(&x.body.list),
                S::Range(x) => self.collect_labels(&x.body.list),
                S::Switch(x) => {
                    for c in &x.block.body {
                        self.collect_labels(&c.body);
                    }
                }
                S::TypeSwitch(x) => {
                    for c in &x.block.body {
                        self.collect_labels(&c.body);
                    }
                }
                S::Select(x) => {
                    for c in &x.body.body {
                        self.collect_labels(&c.body);
                    }
                }
                _ => {}
            }
        }
    }

    fn block(&mut self, body: &'a ast::BlockStmt) {
        self.enter(HashMap::new());
        for stmt in &body.list {
            self.stmt(stmt);
        }
        self.leave();
    }

    fn assignment(&mut self, stmt: &'a ast::AssignStmt) {
        self.operators.insert(stmt.pos);
        let mut types: Vec<_> = stmt.right.iter().map(|e| self.expr(e)).collect();
        if types.len() == 1
            && let Type::Tuple(tuple) = &self.types[types[0]]
        {
            types = tuple.clone();
        }
        if types.len() == 1
            && stmt.left.len() == 2
            && stmt.right.first().is_some_and(|e| {
                matches!(e, E::TypeAssert(_) | E::Index(_))
                    || matches!(e, E::Operation(x) if x.op == Operator::Arrow)
            })
        {
            types.push(self.add_type(Type::Basic(BOOL)));
        }
        for (i, e) in stmt.left.iter().enumerate() {
            if stmt.op == Operator::Define
                && let E::Ident(name) = e
            {
                if let Some(id) = self
                    .scopes
                    .last()
                    .and_then(|scope| scope.names.get(name.name.as_str()))
                    .copied()
                {
                    self.mark(name, id, 0);
                } else {
                    let typ = self.default_type(types.get(i).copied().unwrap_or(0));
                    self.define(name, Kind::Variable, typ, 0, true);
                }
            } else {
                self.expr(e);
            }
        }
    }

    fn stmt(&mut self, stmt: &'a S) {
        match stmt {
            S::Block(body) => self.block(body),
            S::Expr(x) => {
                self.expr(&x.expr);
            }
            S::Assign(x) => self.assignment(x),
            S::Return(x) => {
                for expr in &x.ret {
                    self.expr(expr);
                }
            }
            S::IncDec(x) => {
                self.operators.insert(x.pos);
                self.expr(&x.expr);
            }
            S::Send(x) => {
                self.operators.insert(x.pos);
                self.expr(&x.chan);
                self.expr(&x.value);
            }
            S::Go(x) => {
                self.call(&x.call);
            }
            S::Defer(x) => {
                self.call(&x.call);
            }
            S::If(x) => {
                self.enter(HashMap::new());
                if let Some(init) = &x.init {
                    self.stmt(init);
                }
                self.expr(&x.cond);
                self.block(&x.body);
                if let Some(other) = &x.else_ {
                    self.stmt(other);
                }
                self.leave();
            }
            S::For(x) => {
                self.enter(HashMap::new());
                if let Some(init) = &x.init {
                    self.stmt(init);
                }
                if let Some(cond) = &x.cond {
                    self.stmt(cond);
                }
                if let Some(post) = &x.post {
                    self.stmt(post);
                }
                self.block(&x.body);
                self.leave();
            }
            S::Range(x) => {
                self.enter(HashMap::new());
                let typ = self.expr(&x.expr);
                let base = self.underlying(typ);
                let numeric = self.add_type(Type::Basic(NUMBER));
                let (key, value) = match self.types[base] {
                    Type::Map(k, v) => (k, v),
                    Type::Channel(t) => (t, 0),
                    Type::Array(t) | Type::Slice(t) => (numeric, t),
                    Type::Basic(STRING) | Type::Untyped(STRING) => (numeric, numeric),
                    _ => (self.default_type(typ), 0),
                };
                // gopls omits the assignment operator in a range clause.
                for (expr, typ) in [(x.key.as_ref(), key), (x.value.as_ref(), value)] {
                    if let Some(expr) = expr {
                        if x.op.is_some_and(|(_, op)| op == Operator::Define)
                            && let E::Ident(name) = expr
                        {
                            self.define(name, Kind::Variable, typ, 0, true);
                        } else {
                            self.expr(expr);
                        }
                    }
                }
                self.block(&x.body);
                self.leave();
            }
            S::Switch(x) => {
                self.enter(HashMap::new());
                if let Some(init) = &x.init {
                    self.stmt(init);
                }
                if let Some(tag) = &x.tag {
                    self.expr(tag);
                }
                for case in &x.block.body {
                    for expr in &case.list {
                        self.expr(expr);
                    }
                    self.enter(HashMap::new());
                    for stmt in case.body.iter() {
                        self.stmt(stmt);
                    }
                    self.leave();
                }
                self.leave();
            }
            S::TypeSwitch(x) => self.type_switch(x),
            S::Select(x) => {
                for clause in &x.body.body {
                    self.enter(HashMap::new());
                    if let Some(comm) = &clause.comm {
                        self.stmt(comm);
                    }
                    for stmt in clause.body.iter() {
                        self.stmt(stmt);
                    }
                    self.leave();
                }
            }
            S::Label(x) => {
                if let Some(id) = self
                    .labels
                    .last()
                    .and_then(|m| m.get(x.name.name.as_str()))
                    .copied()
                {
                    self.mark(&x.name, id, DEFINITION);
                }
                self.stmt(&x.stmt);
            }
            S::Branch(x) => {
                if let Some(name) = &x.ident
                    && let Some(id) = self
                        .labels
                        .last()
                        .and_then(|m| m.get(name.name.as_str()))
                        .copied()
                {
                    self.mark(name, id, 0);
                }
            }
            S::Declaration(decl) => match decl {
                ast::DeclStmt::Type(group) => {
                    for spec in &group.specs {
                        self.type_spec(spec, false);
                    }
                }
                ast::DeclStmt::Variable(group) => {
                    for spec in &group.specs {
                        self.values(&spec.name, spec.typ.as_ref(), &spec.values, false, false);
                    }
                }
                ast::DeclStmt::Const(group) => {
                    let mut inherited = 0;
                    for spec in &group.specs {
                        let current =
                            self.values(&spec.name, spec.typ.as_ref(), &spec.values, true, false);
                        if !spec.values.is_empty() {
                            inherited = current.unwrap_or(0);
                        }
                        if spec.values.is_empty() {
                            for name in &spec.name {
                                if let Some(id) = self.occurrences.get(&name.pos).map(|o| o.symbol)
                                {
                                    self.symbols[id].typ = inherited;
                                }
                            }
                        }
                    }
                }
            },
            S::Empty(_) => {}
        }
    }

    fn type_switch(&mut self, x: &'a ast::TypeSwitchStmt) {
        self.enter(HashMap::new());
        if let Some(init) = &x.init {
            self.stmt(init);
        }
        let mut binding = None;
        let mut source_type = 0;
        if let Some(tag) = &x.tag {
            if let S::Assign(assign) = tag.as_ref() {
                self.operators.insert(assign.pos);
                for expr in &assign.right {
                    if let E::TypeAssert(assertion) = expr {
                        source_type = self.expr(&assertion.left);
                    } else {
                        self.expr(expr);
                    }
                }
                if let Some(E::Ident(name)) = assign.left.first() {
                    binding = Some(name);
                    let shadow = if self.lookup(&name.name).is_some() {
                        SHADOWING
                    } else {
                        0
                    };
                    self.mark_fallback(name.pos, Kind::Variable, DEFINITION | shadow);
                }
            } else {
                self.stmt(tag);
            }
        }
        for clause in &x.block.body {
            let types: Vec<_> = clause.list.iter().map(|e| self.type_expr(e)).collect();
            let typ = if types.len() == 1
                && !matches!(clause.list.first(), Some(E::Ident(id)) if id.name == "nil")
            {
                types[0]
            } else {
                source_type
            };
            self.enter(HashMap::new());
            if let Some(name) = binding {
                let id = self.add_symbol(Kind::Variable, typ, 0);
                self.bind(&name.name, id);
            }
            for stmt in clause.body.iter() {
                self.stmt(stmt);
            }
            self.leave();
        }
        self.leave();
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

    fn finish(self, source: &str, tokens: &[TokenSpan]) -> (Facts, TypeContext) {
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
        let mut marks = HashMap::with_capacity(self.occurrences.len() + self.fallback.len());
        for (pos, occurrence) in &self.occurrences {
            let mut classification = classifications[occurrence.symbol];
            if let Some(typ) = occurrence.typ {
                classification.modifiers = self.symbols[occurrence.symbol].modifiers | flags(typ);
            }
            classification.modifiers |= occurrence.modifiers;
            marks.insert(*pos, classification);
        }
        let doc_links = self.doc_links(source, tokens, &underlying, &classifications);
        marks.extend(self.fallback);
        let facts = Facts {
            marks,
            doc_links,
            strings: self.strings,
            operators: self.operators,
        };
        (facts, self.type_context)
    }
}

fn embedded_ident(expr: &E) -> Option<&ast::Ident> {
    match expr {
        E::Ident(name) => Some(name),
        E::Selector(x) => Some(&x.sel),
        E::Star(x) => embedded_ident(&x.right),
        E::TypePointer(x) => embedded_ident(&x.typ),
        E::Index(x) => embedded_ident(&x.left),
        E::IndexList(x) => embedded_ident(&x.left),
        _ => None,
    }
}

fn is_variadic(signature: &ast::FuncType) -> bool {
    signature
        .params
        .list
        .last()
        .is_some_and(|field| matches!(field.typ, E::Ellipsis(_)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(source: &str) -> Facts {
        let (file, tokens) = gosyn::parse_source_with_tokens(source).unwrap();
        analyze(&file, source, &tokens).0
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
        let facts = facts(source);
        let uses: Vec<_> = source
            .match_indices("len")
            .map(|(pos, _)| facts.marks[&pos])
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
        let file = gosyn::parse_source(source).unwrap();
        let mut analysis = Analysis::new();
        analysis.file(&file);
        let reference = |name: &str| {
            let symbol = analysis.occurrences[&source.find(name).unwrap()].symbol;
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
    fn cyclic_type_names_resolve_to_unknown_without_hiding_valid_links() {
        let source = "package p\ntype A B\ntype B A\nvar v A\n// [A.Missing] [B]\n";
        let facts = facts(source);
        assert_eq!(
            facts.marks[&source.find("v A").unwrap()].modifiers,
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
        assert_eq!(
            facts(source).operators,
            HashSet::from([source.find("+=").unwrap(), source.find("= i").unwrap()])
        );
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
        let facts = facts(source);
        for (name, flag) in [
            ("n1", NUMBER),
            ("s1", STRING),
            ("s2", STRING),
            ("n2", NUMBER),
            ("s3", STRING),
            ("n3", NUMBER),
        ] {
            let mark = facts.marks[&source.find(name).unwrap()];
            assert_eq!(mark.modifiers, DEFINITION | flag, "{name}");
        }
    }
}
