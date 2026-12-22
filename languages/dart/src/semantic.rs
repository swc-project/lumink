//! Collect names, lexical scopes and links to explicit types from parser events.
//! Resolve after the last declaration to allow forward references.

use std::collections::HashMap;

use lumink_core::{Legend, SemanticToken, TokenTypeId};

use crate::parser::{Binding, Event, EventKind, Group, Role, Sink, Span, span_text};

mod core;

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
    ],
};

const DECLARATION: u32 = 1;
const READONLY: u32 = 2;
const LABEL: u32 = 4;
const CONSTRUCTOR: u32 = 8;
const ANNOTATION: u32 = 16;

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

fn classify(binding: Binding) -> (Kind, u32) {
    match binding {
        Binding::Class | Binding::Mixin => (Kind::Class, 0),
        Binding::Enum => (Kind::Enum, 0),
        Binding::Extension | Binding::TypeAlias => (Kind::Type, 0),
        Binding::TypeParameter => (Kind::TypeParameter, 0),
        Binding::EnumMember => (Kind::EnumMember, READONLY),
        Binding::Function => (Kind::Function, 0),
        Binding::ConstructorType => (Kind::Class, CONSTRUCTOR),
        Binding::Constructor => (Kind::Method, CONSTRUCTOR),
        Binding::Method | Binding::Operator => (Kind::Method, 0),
        Binding::Accessor => (Kind::Property, 0),
        Binding::Parameter | Binding::SuperParameter => (Kind::Parameter, 0),
        Binding::Field { readonly } => (Kind::Property, if readonly { READONLY } else { 0 }),
        Binding::Variable { readonly } => (Kind::Variable, if readonly { READONLY } else { 0 }),
        Binding::Label => (Kind::Label, 0),
        Binding::Import => (Kind::Namespace, 0),
    }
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
    // Name indices, never inferred types. Nested initializers have their own scopes.
    declared_type: u32,
    superclass: u32,
    // Saturates at LOCAL_LIMIT + 1 once this scope has a hash index.
    count: u8,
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
            superclass: NO_NAME,
            count: 0,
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

fn introduces_scope(group: Group) -> bool {
    matches!(
        group,
        Group::TypeBody(_)
            | Group::PrimaryBody
            | Group::FunctionFormal
            | Group::Function
            | Group::Block
            | Group::Case
            | Group::Loop
            | Group::Condition
            | Group::Alias
            | Group::RecordType
            | Group::FunctionType
    )
}

#[derive(Clone, Copy, PartialEq)]
enum Origin {
    Lexical,
    Qualified,
    Shorthand,
    CoreCombinator,
}

// Recognize a direct receiver or the start of a typed initializer. Comments
// between the name, equals sign, dot and selector are transparent.
#[derive(Clone, Copy, PartialEq)]
enum Tail {
    Other,
    Bare,
    Dot,
    Declarator,
    Initializer,
    ShorthandDot,
}

struct Name {
    span: Span,
    role: Role,
    origin: Origin,
    scope: u32,
    // Body scope for a type declaration, type name for an explicitly
    // typed binding or dot shorthand. NO_NAME for all other names.
    link: u32,
    // Previous declaration in this scope.
    previous: u32,
}

pub(super) struct Bindings<'a> {
    source: &'a str,
    current: usize,
    scopes: Vec<Scope>,
    symbols: HashMap<(usize, &'a str), Symbol>,
    names: Vec<Name>,
    imports: core::Imports<'a>,
    directive: Option<core::Directive<'a>>,
    tail: Tail,
}

impl<'a> Bindings<'a> {
    pub(super) fn new(source: &'a str) -> Self {
        Self {
            source,
            current: 0,
            scopes: Vec::new(),
            symbols: HashMap::new(),
            names: Vec::new(),
            imports: core::Imports::default(),
            directive: None,
            tail: Tail::Other,
        }
    }
}

impl Sink for Bindings<'_> {
    fn reserve(&mut self, tokens: usize) {
        // Scanner counts track identifier density better than source bytes,
        // especially for documentation-heavy libraries and short test cases.
        self.names.reserve_exact(tokens / 4 + tokens / 8 + 4);
        self.scopes.reserve_exact(tokens / 10 + 4);
        self.scopes.push(Scope::new(0, None));
    }

    #[inline]
    fn event(&mut self, event: Event) {
        if let Some(directive) = &mut self.directive {
            if event.kind == EventKind::End(Group::Directive) {
                self.imports.add(directive);
                self.directive = None;
            } else if directive.event(event.kind, span_text(self.source, event.span)) {
                self.name(event.span, Role::Value, Origin::CoreCombinator);
            } else if let EventKind::Name(role @ Role::Declaration(Binding::Import)) = event.kind {
                self.name(event.span, role, Origin::Lexical);
            }
            return;
        }
        let previous = std::mem::replace(&mut self.tail, Tail::Other);
        match event.kind {
            EventKind::Comment { .. } => self.tail = previous,
            EventKind::Begin(Group::Directive) => self.directive = Some(core::Directive::default()),
            EventKind::Begin(Group::TypedDeclaration) => {
                self.scopes[self.current].declared_type = self.names.len() as u32;
            }
            EventKind::End(Group::TypedDeclaration) => {
                self.scopes[self.current].declared_type = NO_NAME;
            }
            EventKind::Begin(group) if introduces_scope(group) => {
                self.scopes.push(Scope::new(self.current, Some(group)));
                self.current = self.scopes.len() - 1;
                if let Group::TypeBody(binding) = group
                    && let Some(owner) = self.names.last_mut()
                    && owner.role == Role::Declaration(binding)
                    && owner.link == NO_NAME
                {
                    owner.link = self.current as u32;
                }
            }
            EventKind::End(group) if introduces_scope(group) => {
                self.current = self.scopes[self.current].parent;
            }
            EventKind::Operator
                if previous == Tail::Declarator && span_text(self.source, event.span) == "=" =>
            {
                self.tail = Tail::Initializer;
            }
            EventKind::Delimiter
                if matches!(previous, Tail::Bare | Tail::Initializer)
                    && self.source.as_bytes()[event.span.start as usize] == b'.' =>
            {
                self.tail = if previous == Tail::Bare {
                    Tail::Dot
                } else {
                    Tail::ShorthandDot
                };
            }
            EventKind::Name(role) => {
                let origin = if previous == Tail::Dot
                    && matches!(
                        role,
                        Role::Type
                            | Role::Method
                            | Role::Property
                            | Role::ConstructorTarget
                            | Role::AnnotationMember
                    ) {
                    Origin::Qualified
                } else if previous == Tail::ShorthandDot && role == Role::Property {
                    Origin::Shorthand
                } else {
                    Origin::Lexical
                };
                self.name(event.span, role, origin);
            }
            _ => {}
        }
    }
}

impl<'a> Bindings<'a> {
    #[inline]
    fn name(&mut self, span: Span, role: Role, origin: Origin) {
        let text = span_text(self.source, span);
        if text == "_"
            && !matches!(
                role,
                Role::Declaration(Binding::Constructor) | Role::ConstructorTarget
            )
        {
            return;
        }
        let mut link = NO_NAME;
        let previous = if let Role::Declaration(binding) = role
            // Constructors, operators and labels do not bind ordinary names.
            && !matches!(binding, Binding::ConstructorType | Binding::Constructor | Binding::Operator | Binding::Label)
        {
            // Signatures introduce a scope for type parameters.
            // The declared function or alias binds in the parent.
            let scope = match binding {
                Binding::Parameter | Binding::SuperParameter | Binding::Field { .. }
                    if self.scopes[self.current].group == Some(Group::FunctionFormal) =>
                {
                    self.scopes[self.current].parent
                }
                Binding::Function | Binding::Method | Binding::Accessor | Binding::TypeAlias => {
                    self.scopes[self.current].parent
                }
                _ => self.current,
            };
            link = self.scopes[self.current].declared_type;
            if link != NO_NAME
                && matches!(binding, Binding::Variable { .. } | Binding::Field { .. })
            {
                self.tail = Tail::Declarator;
            }
            self.declare(scope, text, binding)
        } else {
            if role == Role::Superclass {
                self.scopes[self.current].superclass = self.names.len() as u32;
            } else if origin == Origin::Shorthand {
                link = self.scopes[self.current].declared_type;
            } else if origin == Origin::Lexical
                && matches!(role, Role::Type | Role::Value | Role::Annotation)
            {
                self.tail = Tail::Bare;
            }
            NO_NAME
        };
        self.names.push(Name {
            span,
            role,
            origin,
            scope: self.current as u32,
            link,
            previous,
        });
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

    fn lookup(&self, name: &Name) -> Option<Symbol> {
        let text = span_text(self.source, name.span);
        let initial = initial_bit(text);
        let mut scope = name.scope as usize;
        let mut in_method = false;
        let member_only = matches!(name.role, Role::ThisMember | Role::InitializerField);
        loop {
            let parent = &self.scopes[scope];
            let member = matches!(parent.group, Some(Group::TypeBody(_)));
            // Primary parameters are visible to initializers and the primary
            // body, but not to other methods or explicit field references.
            match parent.group {
                Some(Group::Function) => in_method = true,
                Some(Group::PrimaryBody) => in_method = false,
                _ => {}
            }
            if parent.initials & initial != 0
                && (!member_only || member)
                && let Some(symbol) = self.symbol(scope, text)
                && !(member && symbol.binding == Binding::Parameter && (in_method || member_only))
                && (scope == 0
                    || member
                    || symbol.binding == Binding::TypeParameter
                    || self.names[symbol.index as usize].span.start <= name.span.start)
            {
                return Some(symbol);
            }
            if scope == 0 || (member && member_only) {
                break;
            }
            scope = parent.parent;
        }
        None
    }

    fn local_type(&self, index: u32) -> Option<Symbol> {
        let name = self.names.get(index as usize)?;
        // Classes and enums must be declared at the top level. Still check
        // the lexical scopes on a potential hit for type parameter shadowing.
        if !matches!(name.role, Role::Type | Role::Superclass)
            || self.scopes[0].initials & initial_bit(span_text(self.source, name.span)) == 0
        {
            return None;
        }
        let symbol = self.lookup(name)?;
        matches!(
            symbol.binding,
            Binding::Class | Binding::Mixin | Binding::Enum
        )
        .then_some(symbol)
    }

    fn reference(&self, name: &Name) -> Option<Symbol> {
        let symbol = self.lookup(name)?;
        if symbol.binding != Binding::SuperParameter {
            return Some(symbol);
        }
        // A forwarded argument is visible to initializers. References in the
        // body (including its closures) resolve against the class hierarchy.
        let formal = self.names[symbol.index as usize].scope as usize;
        let mut scope = name.scope as usize;
        while scope != 0 && scope != formal {
            let child = &self.scopes[scope];
            if child.parent == formal && child.group == Some(Group::Block) {
                return self.member(
                    self.scopes[formal].parent,
                    span_text(self.source, name.span),
                );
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
            let base = self.local_type(table.superclass)?;
            scope = self.body(base)?;
        }
        None
    }

    fn annotation(binding: Binding) -> (Kind, u32) {
        match binding {
            Binding::Import => (Kind::Namespace, 0),
            Binding::Variable { readonly: true } => (Kind::Property, ANNOTATION | READONLY),
            Binding::Class
            | Binding::Enum
            | Binding::EnumMember
            | Binding::Field { readonly: true } => {
                let (kind, flags) = classify(binding);
                (kind, flags | ANNOTATION)
            }
            _ => (Kind::Annotation, 0),
        }
    }

    fn qualified(&self, name: &Name, receiver: Option<Symbol>) -> Option<(Kind, u32)> {
        let text = span_text(self.source, name.span);
        let receiver = receiver?;
        let declaration = &self.names[receiver.index as usize];
        match receiver.binding {
            Binding::Import => {
                if self
                    .imports
                    .contains_prefixed(span_text(self.source, declaration.span), text)
                {
                    let flags = if name.role == Role::AnnotationMember {
                        ANNOTATION
                    } else {
                        0
                    };
                    return Some((core::kind(text), flags));
                }
                // A redirect to p.C can name an imported type without a suffix.
                if name.role == Role::ConstructorTarget {
                    return Some((Kind::Type, 0));
                }
            }
            Binding::Class | Binding::Enum if name.role == Role::AnnotationMember => {
                let target = self.symbol(self.body(receiver)?, text)?;
                return Some(Self::annotation(target.binding));
            }
            Binding::Enum if matches!(name.role, Role::Property | Role::Method) => {
                if self.symbol(self.body(receiver)?, text)?.binding == Binding::EnumMember {
                    return Some(classify(Binding::EnumMember));
                }
            }
            Binding::Variable { .. } | Binding::Parameter | Binding::Field { .. }
                if name.role == Role::Property && declaration.link != NO_NAME =>
            {
                // A method tear-off has no argument list. A getter or field
                // returning a function is still a property.
                let owner = self.local_type(declaration.link)?;
                if self.member(self.body(owner)?, text)?.binding == Binding::Method {
                    return Some((Kind::Method, 0));
                }
            }
            _ => {}
        }
        None
    }

    fn declaration(&self, name: &Name, binding: Binding) -> (Kind, u32) {
        // The analyzer treats these two owners as references to the
        // enclosing type. Only the suffix declares a constructor name.
        if binding == Binding::ConstructorType {
            match self.scopes[name.scope as usize].group {
                Some(Group::TypeBody(Binding::Enum)) => return (Kind::Enum, 0),
                Some(Group::TypeBody(Binding::Extension)) => return (Kind::Class, 0),
                _ => {}
            }
        }
        let (kind, modifiers) = classify(binding);
        (kind, modifiers | DECLARATION)
    }

    fn resolve_name(&self, name: &Name, previous: &mut Option<Symbol>) -> Option<(Kind, u32)> {
        if name.origin == Origin::CoreCombinator {
            // The analyzer uses the top-level variable in a show/hide list
            // and its getter when the constant is referenced as metadata.
            return Some(match span_text(self.source, name.span) {
                "override" => (Kind::Variable, DECLARATION),
                _ => (Kind::Class, 0),
            });
        }
        if matches!(name.origin, Origin::Qualified | Origin::Shorthand) {
            let receiver = if name.origin == Origin::Qualified {
                *previous
            } else {
                self.local_type(name.link)
            };
            if let Some(token) = self.qualified(name, receiver) {
                return Some(token);
            }
            // A type from another library cannot refer to a local namesake.
            if name.role == Role::Type {
                return Some((Kind::Type, 0));
            }
        }
        Some(match name.role {
            Role::Declaration(binding) => self.declaration(name, binding),
            Role::Label => (Kind::Parameter, LABEL),
            Role::JumpTarget => (Kind::Label, 0),
            Role::Method => (Kind::Method, 0),
            Role::Property | Role::PatternField => (Kind::Property, 0),
            Role::ConstructorTarget => (Kind::Method, CONSTRUCTOR),
            Role::AnnotationMember => (Kind::Annotation, 0),
            Role::Annotation => {
                let text = span_text(self.source, name.span);
                *previous = self.lookup(name);
                match *previous {
                    Some(symbol) => Self::annotation(symbol.binding),
                    None if matches!(text, "override" | "pragma")
                        && self.imports.contains(text) =>
                    {
                        (core::kind(text), ANNOTATION)
                    }
                    _ => (Kind::Annotation, 0),
                }
            }
            role => {
                *previous = self.reference(name);
                if let Some(symbol) = *previous {
                    return Some(classify(symbol.binding));
                }
                let text = span_text(self.source, name.span);
                match role {
                    Role::Type | Role::Superclass | Role::Value if self.imports.contains(text) => {
                        (core::kind(text), 0)
                    }
                    Role::Call => (Kind::Function, 0),
                    Role::Type | Role::Superclass => (Kind::Type, 0),
                    Role::ThisMember | Role::InitializerField => (Kind::Property, 0),
                    _ => return None,
                }
            }
        })
    }

    pub(super) fn resolve(self) -> Vec<SemanticToken> {
        let mut result = Vec::with_capacity(self.names.len());
        // A qualified selector immediately follows its receiver in the name
        // stream. Reuse its resolved declaration, including shadowing and misses.
        let mut previous = None;
        for name in &self.names {
            let token = self.resolve_name(name, &mut previous);
            if let Some((kind, modifiers)) = token {
                result.push(SemanticToken {
                    range: name.span,
                    kind: TokenTypeId(kind as u32),
                    modifiers,
                });
            }
        }
        result
    }
}
