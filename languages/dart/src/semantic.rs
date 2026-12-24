//! Defer name resolution until all declarations are known so a use can
//! precede its declaration.

use std::collections::{HashMap, HashSet};

use lumink_core::{Legend, SemanticToken, TokenTypeId};

use crate::parser::{Binding, Group, Role, Span, span_text};
use events::{Context, Elements, Tail};

mod core;
mod events;
mod roles;

pub(super) const LEGEND: Legend = Legend {
    token_types: &[
        "class",
        "enum",
        "type",
        "typeParameter",
        "enumMember",
        "function",
        "method",
        "parameter",
        "property",
        "variable",
        "namespace",
        "annotation",
        "label",
    ],
    token_modifiers: &[
        "declaration",
        "readonly",
        "label",
        "constructor",
        "annotation",
        "static",
        "instance",
        "importPrefix",
        "wildcard",
    ],
};

#[derive(Clone, Copy)]
enum Kind {
    Class,
    Enum,
    Type,
    TypeParameter,
    EnumMember,
    Function,
    Method,
    Parameter,
    Property,
    Variable,
    Namespace,
    Annotation,
    Label,
}

// Keep a short list of declarations directly in the name buffer. Most
// blocks have only a handful of bindings. Index longer lists once so
// lookup remains bounded even for a generated class with many members.
const LOCAL_LIMIT: u8 = 12;
const NO_NAME: u32 = u32::MAX;
const MAX_BASES: usize = 32;

#[derive(Clone, Copy)]
struct Symbol {
    binding: Binding,
    index: u32,
}

// Colliding first bytes only cause an extra full lookup. Names are nonempty.
fn initial_bit(name: &str) -> u64 {
    1 << (name.as_bytes()[0] & 63)
}

struct Scope {
    parent: usize,
    group: Option<Group>,
    last: u32,
    // The explicit type name of the active declaration and the body scope
    // of a resolved local superclass. Never infer either from an expression.
    declared_type: u32,
    base: u32,
    // Saturates at LOCAL_LIMIT + 1 once this scope has a hash index.
    count: u8,
    static_member: bool,
    constructor: bool,
    // Reject impossible matches before scanning declarations or hashing a name.
    initials: u64,
}

impl Scope {
    fn new(parent: usize, group: Option<Group>) -> Self {
        Self {
            parent,
            group,
            last: NO_NAME,
            declared_type: NO_NAME,
            base: NO_NAME,
            count: 0,
            static_member: false,
            constructor: false,
            initials: 0,
        }
    }

    // A declaration belongs to the scope that binds it, which can be its
    // parent. Follow links instead of traversing intervening nested scopes.
    fn declarations(&self, names: &[Name]) -> impl Iterator<Item = (Span, Symbol)> {
        let mut cursor = self.last;
        std::iter::from_fn(move || {
            let name = names.get(cursor as usize)?;
            let Role::Declaration(binding) = name.role else {
                return None;
            };
            let index = cursor;
            cursor = name.previous;
            Some((name.span, Symbol { binding, index }))
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Origin {
    Lexical,
    Qualified,
    Shorthand,
    CoreCombinator,
    Static,
    Instance,
    Extension,
    Library,
    FieldFormal,
    RecordLabel,
    Wildcard,
}

struct Name {
    span: Span,
    role: Role,
    origin: Origin,
    invoked: bool,
    generic: bool,
    scope: u32,
    // Type declarations link to body scopes. Other links are name indices:
    // explicit types for declarations, receivers for selectors, and resolved
    // declarations for lexical references.
    link: u32,
    // Previous declaration in this scope, or the next selector of a receiver.
    previous: u32,
}

pub(super) struct Bindings<'a> {
    source: &'a str,
    current: usize,
    scopes: Vec<Scope>,
    symbols: HashMap<(usize, &'a str), Symbol>,
    names: Vec<Name>,
    constructors: HashSet<(usize, &'a str)>,
    imports: core::Imports<'a>,
    directive: Option<core::Directive<'a>>,
    tail: Tail,
    pending_elements: Elements,
    contexts: Vec<Context>,
    patterns: usize,
}

impl<'a> Bindings<'a> {
    pub(super) fn new(source: &'a str) -> Self {
        Self {
            source,
            current: 0,
            scopes: Vec::new(),
            symbols: HashMap::new(),
            names: Vec::new(),
            constructors: HashSet::new(),
            imports: core::Imports::default(),
            directive: None,
            tail: Tail::Other,
            pending_elements: Elements::UNKNOWN,
            contexts: Vec::new(),
            patterns: 0,
        }
    }

    fn declare(&mut self, scope: usize, text: &'a str, binding: Binding) -> u32 {
        let table = &mut self.scopes[scope];
        table.initials |= initial_bit(text);
        if table.count < LOCAL_LIMIT {
            table.count += 1;
            // Each name occupies at least one distinct source byte.
            return std::mem::replace(&mut table.last, self.names.len() as u32);
        }
        if table.count == LOCAL_LIMIT {
            // Allocate the index lazily. In large files several class bodies
            // can share this allocation without rehashing the whole index.
            if self.symbols.is_empty() {
                let minimum = usize::from(LOCAL_LIMIT) + 1;
                self.symbols.reserve(minimum.max(self.names.capacity() / 8));
            }
            // Newest first, including recovery from duplicate names.
            for (span, symbol) in table.declarations(&self.names) {
                let key = span_text(self.source, span);
                self.symbols.entry((scope, key)).or_insert(symbol);
            }
            table.count += 1;
        }
        self.symbols.insert(
            (scope, text),
            Symbol {
                binding,
                index: self.names.len() as u32,
            },
        );
        NO_NAME
    }

    #[inline]
    fn symbol(&self, scope: usize, text: &str) -> Option<Symbol> {
        let table = &self.scopes[scope];
        if table.count > LOCAL_LIMIT {
            return self.symbols.get(&(scope, text)).copied();
        }
        table.declarations(&self.names).find_map(|(span, symbol)| {
            ((span.end - span.start) as usize == text.len() && span_text(self.source, span) == text)
                .then_some(symbol)
        })
    }

    fn lookup(&self, name: &Name, text: &str) -> Option<Symbol> {
        let initial = initial_bit(text);
        let mut scope = name.scope as usize;
        let member_only = name.role == Role::ThisMember;
        if member_only {
            while !matches!(self.scopes[scope].group, Some(Group::TypeBody(_))) {
                if scope == 0 {
                    return None;
                }
                scope = self.scopes[scope].parent;
            }
        }
        // Only primary parameters depend on whether a function separates
        // the use from its class. Check each intervening scope at most once.
        let mut cursor = scope;
        let mut visible = true;
        let mut primary_visible = |owner| {
            while cursor != owner {
                let table = &self.scopes[cursor];
                match table.group {
                    Some(Group::Function) => visible = false,
                    Some(Group::PrimaryBody) => visible = true,
                    _ => {}
                }
                cursor = table.parent;
            }
            visible
        };
        loop {
            let table = &self.scopes[scope];
            if table.initials & initial != 0
                && let Some(symbol) = self.symbol(scope, text)
            {
                if matches!(table.group, Some(Group::TypeBody(_))) {
                    if symbol.binding != Binding::Parameter
                        || (!member_only && primary_visible(scope))
                    {
                        return Some(symbol);
                    }
                } else if scope == 0
                    || symbol.binding == Binding::TypeParameter
                    || self.names[symbol.index as usize].span.start <= name.span.start
                {
                    return Some(symbol);
                }
            }
            if table.base != NO_NAME
                && matches!(name.role, Role::ThisMember | Role::Value | Role::Call)
                && let Some(symbol) = self.member(table.base as usize, text)
                && self.names[symbol.index as usize].origin != Origin::Static
            {
                return Some(symbol);
            }
            if scope == 0 || member_only {
                return None;
            }
            scope = table.parent;
        }
    }

    fn bound(&self, name: &Name) -> Option<Symbol> {
        if name.origin != Origin::Lexical {
            return None;
        }
        let index = name.link;
        let Role::Declaration(binding) = self.names.get(index as usize)?.role else {
            return None;
        };
        Some(Symbol { binding, index })
    }

    fn local_type(&self, index: u32) -> Option<Symbol> {
        let name = self.names.get(index as usize)?;
        if !matches!(name.role, Role::Type | Role::Superclass) {
            return None;
        }
        let symbol = self.bound(name)?;
        matches!(
            symbol.binding,
            Binding::Class | Binding::Mixin | Binding::Enum | Binding::Extension
        )
        .then_some(symbol)
    }

    fn reference(&self, name: &Name, text: &str) -> Option<Symbol> {
        let symbol = self.lookup(name, text)?;
        if symbol.binding != Binding::SuperParameter
            && self.names[symbol.index as usize].origin != Origin::FieldFormal
        {
            return Some(symbol);
        }
        // An initializing formal is visible to initializers. References in the
        // body (including its closures) resolve against the class hierarchy.
        let formal = self.names[symbol.index as usize].scope as usize;
        let mut scope = name.scope as usize;
        while scope != 0 && scope != formal {
            let child = &self.scopes[scope];
            if child.parent == formal && child.group == Some(Group::Block) {
                return self.member(self.scopes[formal].parent, text);
            }
            scope = child.parent;
        }
        Some(symbol)
    }

    fn body(&self, symbol: Symbol) -> Option<usize> {
        let scope = self.names[symbol.index as usize].link;
        (scope != NO_NAME).then_some(scope as usize)
    }

    // Follow only explicit local bases. Bound the walk even for cyclic or
    // incomplete class headers in an edit.
    fn member(&self, mut scope: usize, text: &str) -> Option<Symbol> {
        let initial = initial_bit(text);
        for _ in 0..MAX_BASES {
            let table = &self.scopes[scope];
            if !matches!(table.group, Some(Group::TypeBody(_))) {
                break;
            }
            if table.initials & initial != 0
                && let Some(symbol) = self.symbol(scope, text)
                && !matches!(symbol.binding, Binding::Parameter | Binding::TypeParameter)
            {
                return Some(symbol);
            }
            if table.base == NO_NAME {
                return None;
            }
            scope = table.base as usize;
        }
        None
    }

    pub(super) fn resolve(mut self) -> Vec<SemanticToken> {
        // Resolve each explicit type once. A long base or receiver type must
        // not be hashed again at every member access.
        for index in 0..self.names.len() {
            let name = &self.names[index];
            if !matches!(name.role, Role::Type | Role::Superclass) || name.origin != Origin::Lexical
            {
                continue;
            }
            let scope = name.scope as usize;
            let superclass = name.role == Role::Superclass;
            if let Some(symbol) = self.lookup(name, span_text(self.source, name.span)) {
                self.names[index].link = symbol.index;
            }
            if superclass && matches!(self.scopes[scope].group, Some(Group::TypeBody(_))) {
                self.scopes[scope].base = self
                    .local_type(index as u32)
                    .map_or(NO_NAME, |ty| self.names[ty.index as usize].link);
            }
        }
        let mut result = Vec::with_capacity(self.names.len());
        for index in 0..self.names.len() {
            let token = self.resolve_name(index);
            if let Some((kind, modifiers)) = token {
                result.push(SemanticToken {
                    range: self.names[index].span,
                    kind: TokenTypeId(kind as u32),
                    modifiers,
                });
            }
        }
        result
    }
}
