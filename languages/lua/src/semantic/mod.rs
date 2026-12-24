//! The semantic stream distinguishes global names from locals. Keywords
//! stay in the syntax stream so themes can style them independently.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use lumink_core::{ByteRange, Legend, SemanticToken, TokenTypeId};
use lumink_parser_lua::TokenKind as T;

use crate::LuaVersion;

mod builtins;
mod docs;
mod events;
pub(super) use events::Events;
mod keys;
mod values;

use values::{ValueId, Values};

pub(super) const LEGEND: Legend = Legend {
    token_types: &[
        "namespace",
        "type",
        "class",
        "enum",
        "interface",
        "struct",
        "typeParameter",
        "parameter",
        "variable",
        "property",
        "enumMember",
        "event",
        "function",
        "method",
        "macro",
        "keyword",
        "modifier",
        "comment",
        "string",
        "number",
        "regexp",
        "operator",
        "decorator",
    ],
    token_modifiers: &[
        "declaration",
        "definition",
        "readonly",
        "static",
        "deprecated",
        "abstract",
        "async",
        "modification",
        "documentation",
        "defaultLibrary",
        "global",
    ],
};

const DECLARATION: u32 = 1;
const DEFINITION: u32 = 1 << 1;
const READONLY: u32 = 1 << 2;
const STATIC: u32 = 1 << 3;
const ABSTRACT: u32 = 1 << 5;
const ASYNC: u32 = 1 << 6;
const MODIFICATION: u32 = 1 << 7;
const DOCUMENTATION: u32 = 1 << 8;
const DEFAULT_LIBRARY: u32 = 1 << 9;
const GLOBAL: u32 = 1 << 10;

#[derive(Clone, Copy)]
enum BindingKind {
    Local,
    Parameter,
    Global,
    Library,
    Environment,
    SelfValue,
}

struct Binding {
    value: ValueId,
    initial: Option<ValueId>,
    depth: u32,
    first_use: Option<u32>,
    revision: u32,
    kind: BindingKind,
    class: bool,
    attribute: u32,
    function: Option<bool>,
}

impl Binding {
    // During source-order classification, only writes can change this role.
    fn is_function(&mut self, values: &Values) -> bool {
        *self
            .function
            .get_or_insert_with(|| values.is_function(self.initial.unwrap_or(self.value)))
    }
}

#[derive(Clone, Copy)]
enum Role {
    Name {
        binding: usize,
        modifiers: u32,
    },
    Assignment {
        binding: usize,
        value: ValueId,
    },
    FieldAssignment {
        value: ValueId,
        signature: ValueId,
    },
    Field {
        value: ValueId,
        method: bool,
        declaration: bool,
    },
    TableKey,
    ImplicitSelf,
}

struct Occurrence {
    range: ByteRange,
    role: Option<Role>,
}

struct Shadow<'a> {
    name: &'a str,
    previous: Option<usize>,
}

struct Collector<'a> {
    values: Values<'a>,
    bindings: Vec<Binding>,
    // A scoped 'global x' can bypass a local x. Declarations share the
    // value of the global but their attributes expire with the scope.
    globals: HashMap<&'a str, usize>,
    global_attribute: u32,
    visible: HashMap<&'a str, usize>,
    scopes: Vec<(usize, u32, Option<ValueId>)>,
    shadows: Vec<Shadow<'a>>,
    pending_fields: Vec<(&'a str, ValueId)>,
    pending_globals: Option<usize>,
    default_environment: Option<usize>,
    environment: Option<ValueId>,
    occurrences: Vec<Occurrence>,
    docs: docs::Docs<'a>,
}

fn recovered_operand(kind: T, previous: Option<T>) -> bool {
    // LuaLS parseExpUnit falls through to parseName for these reserved
    // words when an operand is required. Retain real parser-token ranges.
    matches!(
        kind,
        T::If
            | T::While
            | T::Return
            | T::Local
            | T::For
            | T::Repeat
            | T::Break
            | T::Goto
            | T::And
            | T::Or
    ) && previous.is_some_and(|previous| {
        matches!(
            previous,
            T::Assign
                | T::Plus
                | T::Minus
                | T::Mul
                | T::Div
                | T::IDiv
                | T::Concat
                | T::Eq
                | T::Ne
                | T::Ge
                | T::Le
                | T::Gt
                | T::Lt
                | T::Mod
                | T::Pow
                | T::BitAnd
                | T::BitOr
                | T::BitXor
                | T::Shl
                | T::Shr
        )
    })
}

impl<'a> Collector<'a> {
    fn new(
        values: Values<'a>,
        library: Vec<(&'static str, ValueId)>,
        version: LuaVersion,
        docs: docs::Docs<'a>,
    ) -> Self {
        let mut collector = Collector {
            values,
            bindings: Vec::with_capacity(library.len()),
            globals: HashMap::with_capacity(library.len()),
            global_attribute: 0,
            visible: HashMap::new(),
            scopes: Vec::new(),
            shadows: Vec::new(),
            pending_fields: Vec::new(),
            pending_globals: None,
            default_environment: None,
            environment: None,
            occurrences: Vec::new(),
            docs,
        };
        for &(name, value) in &library {
            let binding = collector.binding(value, BindingKind::Library, false, 0);
            collector.globals.insert(name, binding);
        }
        collector.pending_fields = library;
        collector.pending_globals = collector.globals.get("_G").copied();
        if !matches!(version, LuaVersion::Lua51 | LuaVersion::LuaJit)
            && let Some(global) = collector.pending_globals
        {
            let value = collector.bindings[global].value;
            collector.default_environment =
                Some(collector.declare("_ENV", value, BindingKind::Environment, false, 0));
        }
        collector
    }

    fn binding(&mut self, value: ValueId, kind: BindingKind, class: bool, attribute: u32) -> usize {
        let id = self.bindings.len();
        self.bindings.push(Binding {
            value,
            initial: None,
            depth: self.scopes.len() as u32,
            first_use: None,
            revision: 0,
            kind,
            class,
            attribute,
            function: None,
        });
        id
    }

    fn declare(
        &mut self,
        name: &'a str,
        value: ValueId,
        kind: BindingKind,
        class: bool,
        attribute: u32,
    ) -> usize {
        let id = self.binding(value, kind, class, attribute);
        if name == "_ENV" && self.default_environment.is_some() {
            self.environment = Some(value);
        }
        let previous = self.visible.insert(name, id);
        self.shadows.push(Shadow { name, previous });
        id
    }

    fn lookup(&mut self, name: &'a str) -> (usize, u32) {
        if let Some(&id) = self.visible.get(name) {
            if Some(id) == self.default_environment
                && let Some(global) = self.pending_globals
            {
                self.populate_global_table(global);
            }
            return (id, 0);
        }
        // Under a rebound _ENV, a free name is a field read. Its spelling
        // still selects the library modifier, but cannot prove callability.
        if let Some(env) = self.environment {
            let kind = self
                .globals
                .get(name)
                .map_or(BindingKind::Global, |&id| self.bindings[id].kind);
            let (value, _) = self.values.read(env, name.into());
            let binding = self.binding(value, kind, false, 0);
            return (binding, self.global_attribute);
        }
        (self.global(name), self.global_attribute)
    }

    fn global(&mut self, name: &'a str) -> usize {
        if let Some(&id) = self.globals.get(name) {
            if self.pending_globals == Some(id) {
                self.populate_global_table(id);
            }
            return id;
        }
        let value = self.values.table();
        let id = self.binding(value, BindingKind::Global, false, 0);
        self.globals.insert(name, id);
        if self.pending_globals.is_some() {
            self.pending_fields.push((name, value));
        } else if let Some(&table) = self.globals.get("_G") {
            self.values
                .declare(self.bindings[table].value, name.into(), value);
        }
        id
    }

    // Materialize the table only on explicit access to _G or its _ENV alias.
    fn populate_global_table(&mut self, id: usize) {
        self.pending_globals = None;
        let table = self.bindings[id].value;
        for (name, value) in self.pending_fields.drain(..) {
            self.values.declare(table, name.into(), value);
        }
    }

    fn push_scope(&mut self) {
        self.scopes
            .push((self.shadows.len(), self.global_attribute, self.environment));
    }

    fn pop_scope(&mut self) {
        if let Some((start, attribute, environment)) = self.scopes.pop() {
            self.global_attribute = attribute;
            self.environment = environment;
            for Shadow { name, previous } in self.shadows.drain(start..).rev() {
                if let Some(id) = previous {
                    self.visible.insert(name, id);
                } else {
                    self.visible.remove(name);
                }
            }
        }
    }

    // Reserve a position before evaluating an initializer or call. Install
    // a declared binding only after its initializer has been evaluated.
    fn reserve(&mut self, range: ByteRange) -> usize {
        let index = self.occurrences.len();
        self.occurrences.push(Occurrence { range, role: None });
        index
    }

    fn declare_at(
        &mut self,
        text: &'a str,
        slot: usize,
        source: Option<ValueId>,
        kind: BindingKind,
        class: bool,
        attribute: u32,
    ) -> ValueId {
        let (kind, value) = match kind {
            BindingKind::Global => {
                let id = self.global(text);
                let base = &self.bindings[id];
                (base.kind, base.value)
            }
            _ => {
                let kind = match text {
                    "self" => BindingKind::SelfValue,
                    "_ENV" => BindingKind::Environment,
                    _ => kind,
                };
                let value = if source.is_some() {
                    self.values.unknown()
                } else {
                    self.values.table()
                };
                (kind, value)
            }
        };
        if let Some(source) = source {
            self.values.copy(source, value);
        }
        let binding = self.declare(text, value, kind, class, attribute);
        if matches!(kind, BindingKind::Local) {
            self.bindings[binding].initial = source;
        }
        self.occurrences[slot].role = Some(Role::Name {
            binding,
            modifiers: DECLARATION,
        });
        value
    }

    fn resolve(self, mut comments: Vec<SemanticToken>) -> Vec<SemanticToken> {
        let Self {
            mut values,
            mut bindings,
            occurrences,
            globals,
            visible,
            scopes,
            shadows,
            pending_fields,
            docs,
            ..
        } = self;
        drop((globals, visible, scopes, shadows, pending_fields, docs));
        values.solve();
        // Annotation overlays can be emitted after the enclosing comment.
        // All name occurrences, including deferred declarations, are already
        // in source order. Merge once instead of sorting all semantic tokens.
        let key = |range: ByteRange| (range.start, range.end);
        debug_assert!(occurrences.is_sorted_by_key(|name| key(name.range)));
        comments.sort_by_key(|t| key(t.range));
        let mut tokens = Vec::with_capacity(occurrences.len() + comments.len());
        let mut comments = comments.into_iter().peekable();
        for Occurrence { range, role } in occurrences {
            // A colon without a call supplies no implicit receiver token.
            let Some(role) = role else { continue };
            while comments.peek().is_some_and(|t| key(t.range) <= key(range)) {
                tokens.push(comments.next().unwrap());
            }
            let (kind, modifiers) = classify(&values, &mut bindings, role);
            tokens.push(SemanticToken {
                range,
                kind: TokenTypeId(kind),
                modifiers,
            });
        }
        tokens.extend(comments);
        tokens
    }
}

fn classify(values: &Values, bindings: &mut [Binding], role: Role) -> (u32, u32) {
    match role {
        Role::Assignment { binding, value } => {
            let target = &mut bindings[binding];
            // LuaLS marks a write of a non-function to a known function
            // as a declaration. A new callable is visible from its write.
            let modifiers = if values.is_function(value) {
                target.function = Some(true);
                0
            } else if target.is_function(values) {
                DECLARATION
            } else {
                0
            };
            name_role(values, target, modifiers)
        }
        Role::TableKey => (9, 0),
        Role::ImplicitSelf => (8, DEFINITION),
        Role::FieldAssignment { value, signature } => {
            let method = values.is_function(value) || values.is_function(signature);
            (if method { 13 } else { 9 }, 0)
        }
        Role::Field {
            value,
            method,
            declaration,
        } => (
            if method || values.is_function(value) {
                13
            } else {
                9
            },
            if declaration { DECLARATION } else { 0 },
        ),
        Role::Name { binding, modifiers } => name_role(values, &mut bindings[binding], modifiers),
    }
}

fn name_role(values: &Values, binding: &mut Binding, modifiers: u32) -> (u32, u32) {
    let function = binding.is_function(values);
    match binding.kind {
        BindingKind::Global | BindingKind::Library => {
            let scope = if matches!(binding.kind, BindingKind::Library) {
                DEFAULT_LIBRARY
            } else {
                GLOBAL
            };
            (
                if function { 12 } else { 8 },
                scope | binding.attribute | modifiers,
            )
        }
        _ if function => (12, modifiers | binding.attribute),
        BindingKind::Environment => (8, READONLY),
        BindingKind::SelfValue => (8, DEFINITION),
        BindingKind::Parameter => (7, modifiers),
        _ if binding.class => (2, 0),
        _ if binding.attribute != 0 => (8, binding.attribute),
        _ => (8, modifiers),
    }
}
