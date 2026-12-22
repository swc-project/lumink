//! Reduce expressions as their last operand arrives. Only live operands,
//! pending declarations and open functions/tables need a stack. Binding IDs
//! outlive scopes so references from nested functions keep the right value.

use super::*;
use lumink_parser_lua::{
    Role as R, Span,
    reduction::{Field, Function, Reduction, ReductionKind as E},
    span_text,
};
use values::FieldKey;

mod annotations;

#[derive(Clone, Copy)]
enum Place {
    Name(usize, Span),
    Member {
        base: ValueId,
        key: Key,
        colon: Option<usize>,
        path: bool,
    },
    Literal(Span),
    Iterator(ValueId),
    Call(ValueId),
    Vararg,
    Other,
}

#[derive(Clone, Copy)]
enum Key {
    Name(Span),
    Literal(Span),
    Dynamic,
}

impl Key {
    fn resolve(self, source: &str) -> Option<FieldKey> {
        match self {
            Self::Name(span) => Some(span_text(source, span).to_owned().into()),
            Self::Literal(span) => keys::literal(span_text(source, span)),
            Self::Dynamic => None,
        }
    }
}

#[derive(Clone, Copy)]
struct Operand {
    value: ValueId,
    place: Place,
}

impl Operand {
    fn key(self) -> Key {
        match self.place {
            Place::Literal(span) => Key::Literal(span),
            _ => Key::Dynamic,
        }
    }

    fn path(self) -> bool {
        matches!(
            self.place,
            Place::Name(..) | Place::Member { path: true, .. }
        )
    }
}

struct Closure<'a> {
    function: ValueId,
    returns: ValueId,
    params: BTreeMap<&'a str, ValueId>,
    vararg: Option<ValueId>,
}

#[derive(Default)]
struct Table {
    next: usize,
    name: Option<Span>,
}

pub(crate) struct Events<'a> {
    source: &'a str,
    version: LuaVersion,
    collector: Collector<'a>,
    stack: Vec<Operand>,
    pending: Vec<(usize, u32)>,
    closures: Vec<Closure<'a>>,
    tables: Vec<Table>,
    function_name: Option<usize>,
    colon: Option<Span>,
    previous: Option<T>,
    docs: annotations::Annotations<'a>,
    inline: Option<(u32, docs::Info<'a>)>,
    assertion: Option<(u32, ValueId)>,
    assignments: Vec<usize>,
    tokens: Vec<SemanticToken>,
}

impl<'a> Events<'a> {
    pub fn new(source: &'a str, version: LuaVersion) -> Self {
        let mut values = Values::default();
        let library = builtins::collect(&mut values, version);
        Self {
            source,
            version,
            collector: Collector::new(values, library, version, docs::Docs::default()),
            stack: Vec::new(),
            pending: Vec::new(),
            closures: Vec::new(),
            tables: Vec::new(),
            function_name: None,
            colon: None,
            previous: None,
            docs: annotations::Annotations::default(),
            inline: None,
            assertion: None,
            assignments: Vec::new(),
            tokens: Vec::new(),
        }
    }

    pub fn comment(&mut self, span: Span, long: bool) {
        let mut start = span.start + if long { 2 } else { 0 };
        for line in self.source[start as usize..span.end as usize].split_inclusive('\n') {
            let end = start + line.trim_end_matches(['\r', '\n']).len() as u32;
            if end > start {
                self.tokens.push(SemanticToken {
                    range: (start..end).into(),
                    kind: TokenTypeId(17),
                    modifiers: 0,
                });
            }
            start += line.len() as u32;
        }
    }

    pub fn token(&mut self, kind: T, role: R, span: Span, recovered: bool) {
        if recovered_operand(kind, self.previous) {
            self.reference(span);
        }
        self.previous = Some(kind);
        if kind == T::Colon {
            self.colon = Some(span);
        }
        if kind != T::Name {
            return;
        }
        if recovered {
            return self.recovered_name(role, span);
        }
        match role {
            R::LocalFunction | R::GlobalFunction => {
                self.function_name = Some(self.collector.reserve(span));
            }
            R::Parameter => {
                let name = span_text(self.source, span);
                let annotation = self.closures.last().unwrap().params.get(name).copied();
                let slot = self.collector.reserve(span);
                self.collector
                    .declare_at(name, slot, annotation, BindingKind::Parameter, false, 0);
            }
            R::TableKey => {
                self.tables.last_mut().unwrap().name = Some(span);
                self.mark(span, Role::TableKey);
            }
            R::Field | R::FieldCallee | R::FieldFunction | R::Method | R::MethodFunction => {
                let colon = if matches!(role, R::Method | R::MethodFunction) {
                    self.colon.take().map(|range| self.collector.reserve(range))
                } else {
                    None
                };
                let value = self.member(Key::Name(span), colon);
                self.mark(
                    span,
                    Role::Field {
                        value,
                        method: role != R::Field,
                        declaration: role == R::MethodFunction,
                    },
                );
            }
            _ => {}
        }
    }

    // Retain the visible declaration or use without pushing operands,
    // publishing a shadowing binding or writing a member of the receiver.
    #[cold]
    fn recovered_name(&mut self, role: R, span: Span) {
        let occurrence = match role {
            R::Local
            | R::LocalFunction
            | R::Global
            | R::GlobalFunction
            | R::LoopVariable
            | R::Parameter => {
                let kind = match role {
                    R::Parameter => BindingKind::Parameter,
                    R::Global | R::GlobalFunction => BindingKind::Global,
                    _ => BindingKind::Local,
                };
                let mut value = self.collector.values.unknown();
                if matches!(role, R::LocalFunction | R::GlobalFunction) {
                    value = self.collector.values.function(value);
                }
                let binding = self.collector.binding(value, kind, false, 0);
                Role::Name {
                    binding,
                    modifiers: DECLARATION,
                }
            }
            R::Variable | R::Callee | R::Function => {
                self.reference(span);
                return;
            }
            R::TableKey => Role::TableKey,
            R::Field | R::FieldCallee | R::FieldFunction | R::Method | R::MethodFunction => {
                Role::Field {
                    value: self.collector.values.unknown(),
                    method: role != R::Field,
                    declaration: role == R::MethodFunction,
                }
            }
            _ => return,
        };
        self.mark(span, occurrence);
    }

    pub fn reduce(&mut self, event: Reduction) {
        let span = event.span;
        match event.kind {
            E::Atom(T::Name) => {
                let binding = self.reference(span);
                self.stack.push(Operand {
                    value: self.collector.bindings[binding].value,
                    place: Place::Name(binding, span),
                });
            }
            E::Atom(T::Dots) => {
                let value = self
                    .closures
                    .last()
                    .and_then(|f| f.vararg)
                    .unwrap_or_else(|| self.collector.values.unknown());
                self.stack.push(Operand {
                    value,
                    place: Place::Vararg,
                });
            }
            E::Atom(kind) => {
                let value = self.collector.values.unknown();
                let place = if matches!(kind, T::Number | T::String | T::LongString) {
                    Place::Literal(span)
                } else {
                    Place::Other
                };
                self.stack.push(Operand { value, place });
            }
            E::Index => {
                let key = self.pop().key();
                self.member(key, None);
            }
            E::Call(count) => self.call(count as usize),
            E::Unary(_) => {
                self.pop();
                let result = self.collector.values.unknown();
                self.push(result);
            }
            E::Binary(_) | E::Conditional => {
                let right = self.pop();
                let left = self.pop();
                let result = self.collector.values.unknown();
                if event.kind == E::Conditional {
                    self.pop(); // condition
                }
                if matches!(
                    event.kind,
                    E::Conditional
                        | E::Binary(T::And | T::Or | T::LogicalAnd | T::LogicalOr | T::Coalesce)
                ) {
                    self.collector.values.copy(left.value, result);
                    self.collector.values.copy(right.value, result);
                }
                self.push(result);
            }
            E::Paren => self.stack.last_mut().unwrap().place = Place::Other,
            E::TableStart => {
                let value = self.collector.values.table();
                self.push(value);
                self.tables.push(Table::default());
            }
            E::TableField(field) => self.field(field),
            E::TableEnd => {
                self.tables.pop();
            }
            E::Binding { attribute } => {
                let modifier = self.attribute(attribute);
                self.pending.push((self.collector.reserve(span), modifier));
            }
            E::Local { names, values } => self.declaration(span, names, values, BindingKind::Local),
            E::Global { names, values } => {
                self.declaration(span, names, values, BindingKind::Global)
            }
            E::GlobalDefault { attribute } => {
                self.collector.global_attribute = self.attribute(attribute);
                self.previous = None;
            }
            E::For {
                names,
                values,
                generic,
            } => self.for_loop(names as usize, values as usize, generic),
            E::CompoundAssignment => {
                // Arithmetic, bitwise and concatenation updates never forward
                // the RHS function or table identity to the assigned place.
                self.pop();
                self.assignment(1, 0);
            }
            E::Assignment { targets, values } => self.assignment(targets as usize, values as usize),
            E::FunctionInitializer => self.collector.docs.initializer = Some(span),
            E::FunctionStart(kind) => {
                let docs = &mut self.collector.docs;
                let owner = docs
                    .initializer
                    .take()
                    .filter(|s| s.end == span.start && !docs.owners.contains_key(&span.start))
                    .map_or(span.start, |s| s.start);
                self.function(kind, owner);
            }
            E::FunctionEnd(kind) => {
                self.collector.pop_scope();
                let closure = self.closures.pop().unwrap();
                if kind == Function::Anonymous {
                    self.push(closure.function);
                }
            }
            E::Return(count) => {
                let base = self.stack.len() - count as usize;
                if count > 0
                    && let Some(closure) = self.closures.last()
                {
                    self.collector
                        .values
                        .copy(self.stack[base].value, closure.returns);
                }
                self.stack.truncate(base);
            }
            E::Condition | E::CallStatement => {
                self.pop();
            }
            E::ScopeStart => self.collector.push_scope(),
            E::ScopeEnd => self.collector.pop_scope(),
        }
        if let Some((end, value)) = self.assertion.take()
            && end == span.end
            && matches!(
                event.kind,
                E::Atom(_)
                    | E::Index
                    | E::Call(_)
                    | E::Paren
                    | E::TableEnd
                    | E::FunctionEnd(Function::Anonymous)
            )
        {
            self.assert_operand(end, value);
        }
    }

    // An inline @as changes only this use. Keep the original binding intact.
    fn assert_operand(&mut self, end: u32, value: ValueId) {
        let Some(operand) = self.stack.last_mut() else {
            return;
        };
        operand.value = value;
        let Some(last) = self
            .collector
            .occurrences
            .last_mut()
            .filter(|o| o.range.end == end)
        else {
            return;
        };
        match &mut last.role {
            Some(Role::Name { binding, .. }) => {
                let original = &self.collector.bindings[*binding];
                self.collector.bindings.push(Binding { value, ..*original });
                *binding = self.collector.bindings.len() - 1;
            }
            Some(Role::Field { value: field, .. }) => *field = value,
            _ => {}
        }
    }

    fn mark(&mut self, range: Span, role: Role) {
        self.collector.occurrences.push(Occurrence {
            range,
            role: Some(role),
        });
    }

    fn reference(&mut self, span: Span) -> usize {
        let (binding, modifiers) = self.collector.lookup(span_text(self.source, span));
        self.mark(span, Role::Name { binding, modifiers });
        binding
    }

    fn pop(&mut self) -> Operand {
        self.stack.pop().expect("expression operand")
    }

    fn push(&mut self, value: ValueId) {
        self.stack.push(Operand {
            value,
            place: Place::Other,
        });
    }

    fn member(&mut self, key: Key, colon: Option<usize>) -> ValueId {
        let base = self.pop();
        let values = &mut self.collector.values;
        let field = key.resolve(self.source);
        let path = base.path() && field.is_some();
        let value = match field {
            Some(field) => values.read(base.value, field),
            None => values.unknown(),
        };
        self.stack.push(Operand {
            value,
            place: Place::Member {
                base: base.value,
                key,
                colon,
                path,
            },
        });
        value
    }

    fn write(&mut self, target: Operand, value: ValueId) {
        match target.place {
            Place::Name(_, _) => self.collector.values.copy(value, target.value),
            Place::Member { base, key, .. } => {
                if let Some(key) = key.resolve(self.source) {
                    self.collector.values.write(base, key, value);
                } else {
                    self.collector.values.write_items(base, value);
                }
            }
            _ => {}
        }
    }

    fn call(&mut self, count: usize) {
        let base = self.stack.len() - count;
        let first = self.stack.get(base).copied();
        self.stack.truncate(base);
        let callee = self.pop();
        let mut place = Place::Call(callee.value);
        let name = match callee.place {
            Place::Member {
                colon: Some(slot), ..
            } => {
                self.collector.occurrences[slot].role = Some(Role::ImplicitSelf);
                None
            }
            Place::Name(id, span)
                if matches!(self.collector.bindings[id].kind, BindingKind::Library) =>
            {
                Some(span_text(self.source, span))
            }
            _ => None,
        };
        let value = match (name, first) {
            (Some("assert" | "setmetatable"), Some(arg)) => arg.value,
            _ => self.collector.values.call(callee.value, 0),
        };
        if matches!(name, Some("pairs" | "ipairs" | "next"))
            && let Some(arg) = first
            && arg.path()
        {
            place = Place::Iterator(arg.value);
        }
        self.stack.push(Operand { value, place });
    }

    fn field(&mut self, field: Field) {
        let value = self.pop().value;
        let table = self.tables.last_mut().unwrap();
        let key = match field {
            Field::Named => Key::Name(table.name.take().unwrap()).resolve(self.source),
            Field::Computed => self.pop().key().resolve(self.source),
            Field::Array => {
                table.next += 1;
                Some(FieldKey::Number(table.next.to_string()))
            }
        };
        let base = self.stack.last().unwrap().value;
        if let Some(key) = key {
            self.collector.values.write(base, key, value);
        } else {
            self.collector.values.write_items(base, value);
        }
    }

    fn attribute(&self, attribute: Option<Span>) -> u32 {
        match attribute.map(|span| span_text(self.source, span)) {
            Some("const") => READONLY,
            Some("close") => ABSTRACT,
            _ => 0,
        }
    }

    fn declaration(&mut self, span: Span, names: u32, values: u32, kind: BindingKind) {
        // A closing '>' is not an operator requiring another operand.
        self.previous = None;
        let base = self.stack.len() - values as usize;
        // Initializers were evaluated while all these names were still pending.
        let annotation = self
            .inline
            .take()
            .filter(|(end, _)| *end == span.end)
            .map(|(_, info)| info)
            .or_else(|| self.collector.docs.owners.remove(&span.start));
        for (index, (slot, attribute)) in self
            .pending
            .drain(self.pending.len() - names as usize..)
            .enumerate()
        {
            let class = annotation.as_ref().and_then(|a| a.class);
            let source = adjusted(&self.stack[base..], index, &mut self.collector.values);
            let value = self.collector.declare_at(
                span_text(self.source, self.collector.occurrences[slot].range),
                slot,
                source,
                kind,
                class.is_some(),
                attribute,
            );
            if let Some(class) = class {
                self.collector.values.copy(class, value);
            }
            if let Some(&ty) = annotation.as_ref().and_then(|a| a.types.get(index)) {
                self.collector.values.copy(ty, value);
            }
        }
        self.stack.truncate(base);
    }

    fn for_loop(&mut self, names: usize, values: usize, generic: bool) {
        let base = self.stack.len() - values;
        let item = self.stack[base..]
            .iter()
            .rev()
            .find_map(|operand| match operand.place {
                Place::Iterator(table) if generic => Some(self.collector.values.read_items(table)),
                _ => None,
            });
        self.stack.truncate(base);
        for (index, (slot, _)) in self.pending.drain(self.pending.len() - names..).enumerate() {
            let control = self.version == LuaVersion::Lua55 && index == 0;
            self.collector.declare_at(
                span_text(self.source, self.collector.occurrences[slot].range),
                slot,
                if index == 1 { item } else { None },
                BindingKind::Local,
                false,
                if control { READONLY } else { 0 },
            );
        }
    }

    fn assignment(&mut self, targets: usize, values: usize) {
        let rhs = self.stack.len() - values;
        let base = rhs - targets;
        for i in 0..targets {
            let target = self.stack[base + i];
            if let Place::Name(binding, _) = target.place
                && matches!(self.collector.bindings[binding].kind, BindingKind::Global)
            {
                self.assignments.push(binding);
            }
            if let Some(value) = adjusted(&self.stack[rhs..], i, &mut self.collector.values) {
                self.write(target, value);
            }
        }
        self.stack.truncate(base);
    }

    fn function(&mut self, kind: Function, owner: u32) {
        let returns = self.collector.values.unknown();
        let function = self.collector.values.function(returns);
        let mut receiver = None;
        match kind {
            Function::Named => {
                let target = self.pop();
                if let Place::Member {
                    base,
                    colon: Some(_),
                    ..
                } = target.place
                {
                    receiver = Some(base);
                }
                self.write(target, function);
            }
            Function::Local | Function::Global => {
                if let Some(slot) = self.function_name.take() {
                    let name = span_text(self.source, self.collector.occurrences[slot].range);
                    let binding = if kind == Function::Local {
                        BindingKind::Local
                    } else {
                        BindingKind::Global
                    };
                    self.collector
                        .declare_at(name, slot, Some(function), binding, false, 0);
                }
            }
            Function::Anonymous => {}
        }
        let mut closure = Closure {
            function,
            returns,
            params: BTreeMap::new(),
            vararg: None,
        };
        // Consume the signature once. Parameters can use the current frame
        // directly, and a local initializer can still carry a declared type.
        if let std::collections::btree_map::Entry::Occupied(mut entry) =
            self.collector.docs.owners.entry(owner)
        {
            let info = entry.get_mut();
            closure.params = std::mem::take(&mut info.params);
            closure.vararg = info.vararg;
            self.collector
                .values
                .results(returns, &info.returns, info.variadic_return);
            // One explicit signature needs no overload resolution.
            if info.returns.is_empty()
                && let [signature] = info.overloads.as_slice()
            {
                self.collector.values.copy(*signature, function);
            }
            if kind != Function::Anonymous || (info.class.is_none() && info.types.is_empty()) {
                entry.remove();
            }
        }
        self.closures.push(closure);
        self.collector.push_scope();
        if let Some(receiver) = receiver {
            self.collector
                .declare("self", receiver, BindingKind::SelfValue, false, 0);
        }
    }

    pub fn finish(mut self) -> Vec<SemanticToken> {
        debug_assert!(self.stack.is_empty() && self.pending.is_empty());
        debug_assert!(self.closures.is_empty() && self.tables.is_empty());
        if self.collector.docs.meta {
            for id in self.assignments {
                self.collector.bindings[id].kind = BindingKind::Library;
            }
        }
        self.collector.resolve(self.tokens)
    }
}

// Only a final unparenthesized call or vararg expands to fill extra places.
fn adjusted(rhs: &[Operand], position: usize, values: &mut Values) -> Option<ValueId> {
    if let Some(operand) = rhs.get(position) {
        return Some(operand.value);
    }
    let last = rhs.last()?;
    match last.place {
        Place::Call(callee) => Some(values.call(callee, position - rhs.len() + 1)),
        Place::Vararg => Some(last.value),
        _ => None,
    }
}
