//! Reduce grammar events into scopes, a type graph and token facts.
//! Only live operands and unfinished field lists survive between events.

use super::*;
use lumink_parser_go::reduction::{Field, Names, Reduction, Section};
use lumink_parser_go::{Output, Token, TokenId};

#[derive(Clone, Copy)]
struct Source<'a> {
    text: &'a str,
    spans: &'a [Token],
}

impl<'a> Source<'a> {
    fn name(self, id: TokenId) -> Name<'a> {
        Name {
            id: id as usize,
            name: lumink_parser_go::span_text(self.text, self.spans[id as usize].span),
        }
    }

    fn names(self, names: Names) -> impl Iterator<Item = Name<'a>> {
        (names.first..=names.last)
            .filter(move |&id| self.spans[id as usize].kind == TokenKind::Ident)
            .map(move |id| self.name(id))
    }
}

#[derive(Default)]
struct Frame {
    owner: Option<TypeId>,
    generics: Vec<TypeId>,
    fields: Vec<(Field, Option<Names>, TypeId)>,
    interface: bool,
}

#[derive(Clone, Copy, Default)]
struct Value {
    typ: TypeId,
    direct: Option<TokenId>,
    is_type: bool,
    comma_ok: bool,
}

impl Value {
    fn plain(typ: TypeId) -> Self {
        Self {
            typ,
            ..Self::default()
        }
    }
    fn structural(typ: TypeId) -> Self {
        Self {
            typ,
            is_type: true,
            ..Self::default()
        }
    }
}

struct Reducer<'a> {
    input: Source<'a>,
    analysis: Analysis<'a>,
    stack: Vec<Value>,
    frames: Vec<Frame>,
    guards: Vec<(TokenId, TypeId)>,
    inherited: TypeId,
}

pub(super) fn analyze_events(source: &str, output: &Output) -> Facts {
    reduce(source, output).finish(source, &output.tokens)
}

pub(super) fn reduce<'a>(source: &'a str, output: &'a Output) -> Analysis<'a> {
    let mut reducer = Reducer {
        input: Source {
            text: source,
            spans: &output.tokens,
        },
        analysis: Analysis::new(output.tokens.len()),
        stack: Vec::new(),
        frames: Vec::new(),
        guards: Vec::new(),
        inherited: 0,
    };
    reducer.file(output);
    reducer.analysis
}

impl<'a> Reducer<'a> {
    // Bind all package names before entering the file scope. Only section
    // headers are revisited. Each section's operands are evaluated once.
    fn file(&mut self, output: &Output) {
        for (section, _) in output.sections() {
            self.predeclare(section);
        }
        self.analysis.bindings.enter();
        for (section, _) in output.sections() {
            if let Section::Import { alias, path } = section {
                self.import(alias, path);
            }
        }
        for (section, events) in output.sections() {
            if matches!(section, Section::Type(_)) {
                self.replay(events);
            }
        }
        let mut signatures = Vec::new();
        for (section, events) in output.sections() {
            if let Section::Signature { name, .. } = section {
                self.replay(events);
                signatures.push((name, self.analysis.bindings.save_signature()));
            }
        }
        for (section, events) in output.sections() {
            if matches!(section, Section::Var(_) | Section::Const(_)) {
                self.replay(events);
            }
        }
        // Both passes follow source order. Skip declarations without a body.
        let mut signatures = signatures.into_iter();
        for (section, events) in output.sections() {
            if let Section::Body(id) = section {
                let (_, parameters) = signatures
                    .find(|(name, _)| *name == id)
                    .expect("function signature");
                self.analysis.bindings.enter_body(parameters);
                self.replay(events);
                self.analysis.bindings.leave();
            }
        }
        // Unlike new, the builtin make always takes a type. It also
        // disambiguates qualified names missing from the local symbol table.
        for candidate in &output.type_candidates {
            if let Some(id) = candidate.builtin
                && self.input.name(id).name == "make"
                && self
                    .analysis
                    .occurrences
                    .get(id as usize)
                    .is_some_and(|o| self.analysis.symbols[o.symbol].builtin)
                && let Some(mark) = &mut self.analysis.fallback[candidate.id as usize]
            {
                mark.kind = match candidate.role {
                    lumink_parser_go::NameRole::Qualifier => Kind::Namespace,
                    _ => Kind::Type,
                };
            }
        }
    }

    fn predeclare(&mut self, section: Section) {
        let input = self.input;
        let analysis = &mut self.analysis;
        match section {
            Section::Package(id) => analysis.mark_fallback(id as usize, Kind::Namespace, 0),
            Section::Type(id) => {
                self.named_type(input.name(id));
            }
            Section::Signature { name, method } => {
                let name = input.name(name);
                // An init function has no package binding, even when another
                // init in the same file precedes it.
                if method || name.name == "init" {
                    let kind = if method { Kind::Method } else { Kind::Function };
                    let symbol = analysis.add_symbol(kind, 0, 0);
                    analysis.mark(name, symbol, DEFINITION);
                } else {
                    analysis.define(name, Kind::Function, 0, 0, true);
                }
            }
            Section::Var(names) | Section::Const(names) => {
                let flags = if matches!(section, Section::Const(_)) {
                    READONLY
                } else {
                    STATIC
                };
                for name in input.names(names) {
                    analysis.define(name, Kind::Variable, 0, flags, true);
                }
            }
            Section::Import { .. } | Section::Body(_) => {}
        }
    }

    fn import(&mut self, alias: Option<TokenId>, path: TokenId) {
        let input = self.input;
        let analysis = &mut self.analysis;
        let literal = input.name(path);
        let path = literal.name.trim_matches(['"', '`']);
        let known = if path == "unsafe" {
            // Go predeclares the unsafe package. Pointer is a type
            // conversion even when its syntax looks like a call.
            let pointer = analysis.add_type(Type::Basic(POINTER));
            let symbol = analysis.add_symbol(Kind::Type, pointer, 0);
            let members = Scope::from([("Pointer", symbol)]);
            Some(("unsafe", analysis.add_type(Type::Namespace(members))))
        } else {
            analysis.standard_package(path)
        };
        analysis.import(
            alias.map(|id| input.name(id)),
            literal.id,
            literal.name,
            known,
        );
    }

    fn replay(&mut self, events: &[Reduction]) {
        for &event in events {
            self.reduce(event);
        }
        debug_assert!(self.stack.is_empty());
        debug_assert!(self.frames.is_empty());
        debug_assert!(self.guards.is_empty());
    }

    fn pop(&mut self) -> Value {
        self.stack.pop().expect("a reduction follows its operand")
    }

    fn reduce(&mut self, event: Reduction) {
        let input = self.input;
        let analysis = &mut self.analysis;
        match event {
            Reduction::Enter => analysis.bindings.enter(),
            Reduction::Leave => analysis.bindings.leave(),
            Reduction::BeginType(id) => {
                let name = input.name(id);
                let owner = if let Some(declaration) = analysis.occurrences.get(name.id) {
                    analysis.symbols[declaration.symbol].typ
                } else {
                    self.named_type(name)
                };
                self.frames.push(Frame {
                    owner: Some(owner),
                    ..Frame::default()
                });
                self.analysis.bindings.enter();
            }
            Reduction::EndType => {
                let underlying = self.pop().typ;
                let frame = self.frames.pop().expect("matching type");
                let index = frame.owner.expect("named type");
                self.analysis.types[index] = Type::Named {
                    underlying,
                    params: frame.generics,
                };
                self.analysis.bindings.leave();
            }
            Reduction::TypeParameter(id) | Reduction::ReceiverParameter(id) => {
                let typ = analysis.add_type(Type::Parameter(0));
                analysis.define(input.name(id), Kind::TypeParameter, typ, 0, true);
                if matches!(event, Reduction::TypeParameter(_)) {
                    self.frames
                        .last_mut()
                        .expect("type or signature")
                        .generics
                        .push(typ);
                }
            }
            Reduction::Constraint(names) => {
                let bound = self.pop().typ;
                let analysis = &mut self.analysis;
                for name in input.names(names) {
                    let symbol = analysis.declared_symbol(name);
                    analysis.types[analysis.symbols[symbol].typ] = Type::Parameter(bound);
                }
            }
            Reduction::Signature => {
                analysis.bindings.enter();
                self.frames.push(Frame::default());
            }
            Reduction::EndSignature {
                name,
                variadic,
                literal,
            } => self.signature(name, variadic, literal),
            Reduction::Record { interface } => self.frames.push(Frame {
                interface,
                ..Frame::default()
            }),
            Reduction::EndRecord => self.record(),
            Reduction::Field(field, names) => {
                let typ = self.pop().typ;
                self.frames
                    .last_mut()
                    .expect("record or signature")
                    .fields
                    .push((field, names, typ));
            }
            Reduction::Values {
                names,
                count,
                annotation,
                constant,
            } => {
                let types = self.results(count, names);
                let declared = annotation.then(|| self.pop().typ);
                for (i, name) in input.names(names).enumerate() {
                    let mut typ = declared.unwrap_or_else(|| types.get(i).copied().unwrap_or(0));
                    if !constant {
                        typ = self.analysis.default_type(typ);
                    } else if count == 0 {
                        typ = self.inherited;
                    } else if i == 0 {
                        self.inherited = typ;
                    }
                    if let Some(declaration) = self.analysis.occurrences.get(name.id) {
                        self.analysis.symbols[declaration.symbol].typ = typ;
                    } else {
                        self.analysis.define(
                            name,
                            Kind::Variable,
                            typ,
                            if constant { READONLY } else { 0 },
                            true,
                        );
                    }
                }
            }
            Reduction::Define { names, count } => {
                let types = self.results(count, names);
                for (i, name) in input.names(names).enumerate() {
                    let analysis = &mut self.analysis;
                    if let Some(id) = analysis.bindings.current(name.name) {
                        analysis.mark(name, id, 0);
                    } else {
                        let typ = analysis.default_type(types.get(i).copied().unwrap_or(0));
                        analysis.define(name, Kind::Variable, typ, 0, true);
                    }
                }
            }
            Reduction::Range(names) => {
                let typ = self.pop().typ;
                let (instance, base) = self.analysis.container(typ);
                let (key, item) = self.analysis.range_types(typ, base);
                let elements = self.specialize(instance, [key, item]);
                for (name, typ) in input.names(names).zip(elements) {
                    self.analysis.define(name, Kind::Variable, typ, 0, true);
                }
            }
            Reduction::Guard(id) => {
                let name = input.name(id);
                let shadow = if analysis.bindings.lookup(name.name).is_some() {
                    SHADOWING
                } else {
                    0
                };
                analysis.mark_fallback(name.id, Kind::Variable, DEFINITION | shadow);
                let typ = self.pop().typ;
                self.guards.push((id, typ));
            }
            Reduction::Case(count) => {
                let (id, mut typ) = *self.guards.last().expect("type switch guard");
                for _ in 0..count {
                    let alternative = self.pop();
                    if count == 1 && !self.predeclared_nil(alternative) {
                        typ = alternative.typ;
                    }
                }
                self.analysis.bindings.enter();
                let symbol = self.analysis.add_symbol(Kind::Variable, typ, 0);
                self.analysis.bindings.bind(input.name(id).name, symbol);
            }
            Reduction::EndGuard => {
                self.guards.pop();
            }
            Reduction::Label { id, definition } => {
                analysis.mark_fallback(
                    id as usize,
                    Kind::Label,
                    if definition { DEFINITION } else { 0 },
                );
            }
            Reduction::Operator(id) => {
                analysis.operators[id as usize] = true;
            }
            Reduction::Discard => {
                self.pop();
            }
            _ => {
                let value = self.expression(event);
                self.stack.push(value);
            }
        }
    }

    fn named_type(&mut self, name: Name<'a>) -> TypeId {
        let typ = self.analysis.add_type(Type::Named {
            underlying: 0,
            params: Vec::new(),
        });
        self.analysis.define(name, Kind::Type, typ, 0, true);
        typ
    }

    // A type declaration named nil can shadow the predeclared value.
    fn predeclared_nil(&self, value: Value) -> bool {
        value.direct.is_some_and(|id| {
            self.input.name(id).name == "nil"
                && self
                    .analysis
                    .occurrences
                    .get(id as usize)
                    .is_some_and(|o| self.analysis.symbols[o.symbol].builtin)
        })
    }

    // Both var and := allow a second, boolean result from a map lookup,
    // receive or type assertion. Parentheses preserve that property.
    fn results(&mut self, count: u32, names: Names) -> Vec<TypeId> {
        let start = self.stack.len() - count as usize;
        if count == 1 && self.stack[start].comma_ok && self.input.names(names).count() == 2 {
            return vec![self.pop().typ, self.analysis.boolean.default];
        }
        if count == 1
            && let Type::Tuple(tuple) = &self.analysis.types[self.stack[start].typ]
        {
            self.stack.truncate(start);
            return tuple.clone();
        }
        self.stack.drain(start..).map(|v| v.typ).collect()
    }

    fn signature(&mut self, name: Option<TokenId>, variadic: bool, literal: bool) {
        let frame = self.frames.pop().expect("matching signature");
        let mut receiver = None;
        let mut params = Vec::new();
        let mut results = Vec::new();
        // All field types were resolved before binding any parameter names.
        for (field, names, typ) in frame.fields {
            let kind = if field == Field::Result {
                Kind::Variable
            } else {
                Kind::Parameter
            };
            let mut count = 0;
            if let Some(names) = names {
                for name_id in self.input.names(names) {
                    self.analysis
                        .define(name_id, kind, typ, 0, name.is_some() || literal);
                    count += 1;
                }
            }
            let types = std::iter::repeat_n(typ, count.max(1));
            match field {
                Field::Receiver => receiver = Some(typ),
                Field::Parameter => params.extend(types),
                Field::Result => results.extend(types),
                _ => unreachable!("record field in signature"),
            }
        }
        let generics = frame.generics;
        if let Some(name) = name {
            self.analysis.complete_signature(
                self.input.name(name),
                receiver,
                params,
                results,
                generics,
                variadic,
            );
        } else {
            let typ = self.analysis.add_type(Type::Signature {
                params,
                results,
                generics,
                variadic,
            });
            self.stack.push(if literal {
                Value::plain(typ)
            } else {
                Value::structural(typ)
            });
            if !literal {
                self.analysis.bindings.leave();
            }
        }
    }

    fn record(&mut self) {
        let frame = self.frames.pop().expect("matching record");
        let mut members = Scope::new();
        let mut embedded = Vec::new();
        for (field, names, typ) in frame.fields {
            if field == Field::Embedded {
                embedded.push(typ);
            }
            if let Some(names) = names {
                for name in self.input.names(names) {
                    let kind = if frame.interface {
                        Kind::Method
                    } else {
                        Kind::Property
                    };
                    let symbol = self.analysis.add_symbol(kind, typ, 0);
                    // The final name of an embedded type also declares a
                    // field. Its definition takes priority over an unresolved
                    // type use, just as it does for a locally declared type.
                    if field == Field::Embedded {
                        self.analysis.fallback[name.id] = None;
                        self.analysis.symbols[symbol].embedded_builtin =
                            self.analysis.occurrences.get(name.id).is_some_and(|o| {
                                let original = &self.analysis.symbols[o.symbol];
                                original.builtin && original.kind == Kind::Type
                            });
                    }
                    self.analysis.mark(name, symbol, DEFINITION);
                    members.insert(name.name, symbol);
                }
            }
        }
        let typ = self.analysis.add_type(if frame.interface {
            Type::Interface(members)
        } else {
            Type::Struct(members)
        });
        self.analysis.embedded.insert(typ, embedded);
        self.stack.push(Value::structural(typ));
    }

    fn expression(&mut self, event: Reduction) -> Value {
        let input = self.input;
        match event {
            Reduction::Name { id, type_position } => {
                let name = input.name(id);
                let fallback = if type_position {
                    Kind::Type
                } else {
                    Kind::Variable
                };
                let (typ, is_type) = self.analysis.use_ident(name, fallback);
                Value {
                    typ,
                    direct: Some(id),
                    is_type,
                    ..Value::default()
                }
            }
            Reduction::Literal(id) => {
                let typ = if input.spans[id as usize].kind == TokenKind::String {
                    self.analysis.string.untyped
                } else {
                    self.analysis.number.untyped
                };
                Value {
                    typ,
                    direct: Some(id),
                    ..Value::default()
                }
            }
            Reduction::Key(id) => {
                let receiver = self.pop();
                let name = input.name(id);
                let (_, base) = self.analysis.container(receiver.typ);
                // Array indices and map keys are expressions in the outer
                // scope. A field key never refers to a same-named local.
                if matches!(
                    self.analysis.types[base],
                    Type::Array(_) | Type::Slice(_) | Type::Map(_, _)
                ) {
                    self.analysis.use_ident(name, Kind::Variable);
                } else if let Some((symbol, typ)) = self.analysis.member(receiver.typ, name.name)
                    && self.analysis.symbols[symbol].kind == Kind::Property
                {
                    self.analysis
                        .occurrences
                        .record(name.id, symbol, Some(typ), 0);
                } else {
                    self.analysis.mark_fallback(name.id, Kind::Variable, 0);
                }
                receiver
            }
            Reduction::Selector(id) | Reduction::QualifiedType { name: id, .. } => {
                let (receiver, fallback) = if let Reduction::QualifiedType { package, .. } = event {
                    let (typ, _) = self
                        .analysis
                        .use_ident(input.name(package), Kind::Namespace);
                    (Value::plain(typ), Kind::Type)
                } else {
                    (self.pop(), Kind::Variable)
                };
                let name = input.name(id);
                let mut value = Value {
                    direct: Some(id),
                    ..Value::default()
                };
                if let Some((symbol, typ)) = self.analysis.member(receiver.typ, name.name) {
                    self.analysis
                        .occurrences
                        .record(name.id, symbol, Some(typ), 0);
                    value.typ = typ;
                    value.is_type = matches!(
                        self.analysis.symbols[symbol].kind,
                        Kind::Type | Kind::TypeParameter
                    );
                } else {
                    self.analysis.mark_fallback(name.id, fallback, 0);
                    value.is_type = fallback == Kind::Type;
                }
                value
            }
            Reduction::Unary(id) | Reduction::Binary(id) => {
                let token = input.spans[id as usize];
                let lumink_parser_go::token::TokenGroup::Operator(op) = token.kind.group() else {
                    unreachable!("operator event")
                };
                self.analysis.operators[id as usize] = true;
                let right = matches!(event, Reduction::Binary(_)).then(|| self.pop().typ);
                let left = self.pop();
                if op == Operator::Star && right.is_none() {
                    if left.is_type {
                        return Value::structural(self.analysis.add_type(Type::Pointer(left.typ)));
                    }
                    let typ = self.analysis.underlying(left.typ);
                    return match self.analysis.types[typ] {
                        Type::Pointer(element) => Value::plain(element),
                        _ => Value::default(),
                    };
                }
                Value {
                    typ: self.analysis.operation(op, left.typ, right),
                    comma_ok: op == Operator::Arrow && right.is_none(),
                    ..Value::default()
                }
            }
            Reduction::Pointer
            | Reduction::Array
            | Reduction::Slice
            | Reduction::Channel
            | Reduction::Map => {
                let element = self.pop().typ;
                let typ = match event {
                    Reduction::Pointer => Type::Pointer(element),
                    Reduction::Array => Type::Array(element),
                    Reduction::Slice => Type::Slice(element),
                    Reduction::Channel => Type::Channel(element),
                    _ => Type::Map(self.pop().typ, element),
                };
                Value::structural(self.analysis.add_type(typ))
            }
            Reduction::Index { count, instance } => {
                let start = self.stack.len() - count as usize;
                let base = self.stack[start - 1];
                // A value whose type happens to be named is still indexed.
                // Only type names and generic functions take type arguments.
                let instance = instance
                    || base.is_type
                    || matches!(
                        &self.analysis.types[self.analysis.base(base.typ)],
                        Type::Signature { generics, .. } if !generics.is_empty()
                    );
                let typ = if instance {
                    let arguments = self.stack[start..].iter().map(|value| value.typ).collect();
                    self.analysis.add_type(Type::Instance {
                        base: base.typ,
                        arguments,
                    })
                } else {
                    self.indexed_element(base.typ)
                };
                self.stack.truncate(start - 1);
                Value {
                    typ,
                    direct: None,
                    is_type: base.is_type,
                    comma_ok: !instance,
                }
            }
            Reduction::Reslice => {
                let left = self.pop().typ;
                let (typ, base) = self.analysis.container(left);
                Value::plain(match self.analysis.types[base] {
                    Type::Array(element) => {
                        let element = self.specialize(typ, [element])[0];
                        self.analysis.add_type(Type::Slice(element))
                    }
                    _ => left,
                })
            }
            Reduction::Call(count) => self.call(count as usize),
            Reduction::Assert => {
                let typ = self.pop().typ;
                self.pop();
                Value {
                    typ,
                    comma_ok: true,
                    ..Value::default()
                }
            }
            Reduction::Composite(name) => {
                // The opening brace establishes a type even when the name
                // is declared in another file and has no local binding.
                let mut typ = self.pop().typ;
                if let Some(name) = name {
                    if let Some(id) = name.qualifier
                        && let Some(mark) = &mut self.analysis.fallback[id as usize]
                    {
                        mark.kind = Kind::Namespace;
                    }
                    if let Some(mark) = &mut self.analysis.fallback[name.name as usize] {
                        mark.kind = Kind::Type;
                        if name.qualifier.is_none() {
                            typ = self.analysis.external_type(input.name(name.name).name);
                        }
                    }
                }
                Value::plain(typ)
            }
            Reduction::ImplicitComposite => Value::default(),
            Reduction::Nested => {
                let parent = self.stack.last().expect("enclosing literal").typ;
                Value::plain(self.indexed_element(parent))
            }
            Reduction::Paren => Value {
                direct: None,
                ..self.pop()
            },
            _ => unreachable!("statement in operand reduction"),
        }
    }

    fn indexed_element(&mut self, typ: TypeId) -> TypeId {
        let analysis = &mut self.analysis;
        let (typ, base) = analysis.container(typ);
        let element = match analysis.types[base] {
            Type::Basic(STRING) | Type::Untyped(STRING) => return analysis.number.default,
            Type::Array(t) | Type::Slice(t) | Type::Map(_, t) => t,
            _ => return 0,
        };
        self.specialize(typ, [element])[0]
    }

    // Indexing and ranging over an instance see the same concrete element
    // types, including both the key and value of an instantiated map.
    fn specialize<const N: usize>(&mut self, typ: TypeId, elements: [TypeId; N]) -> [TypeId; N] {
        let analysis = &mut self.analysis;
        let Type::Instance { base, arguments } = &analysis.types[analysis.base(typ)] else {
            return elements;
        };
        let Type::Named { params, .. } = &analysis.types[analysis.base(*base)] else {
            return elements;
        };
        let substitutions = params
            .iter()
            .copied()
            .zip(arguments.iter().copied())
            .collect();
        elements.map(|element| analysis.substitute(element, &substitutions))
    }

    fn call(&mut self, count: usize) -> Value {
        let input = self.input;
        let start = self.stack.len() - count;
        let callee = self.stack[start - 1];
        let name = callee.direct.map(|id| input.name(id));
        if let Some(name) = name
            && self.analysis.occurrences.get(name.id).is_none()
        {
            self.analysis.mark_fallback(name.id, Kind::Function, 0);
        }
        let args = &self.stack[start..];
        let typ = if callee.is_type {
            callee.typ
        } else {
            self.analysis.call_result(
                callee.typ,
                name.map(|n| n.name),
                args.first().map_or(0, |v| v.typ),
                args.iter().map(|v| v.typ),
                |index| {
                    let id = args.get(index)?.direct?;
                    let token = input.spans[id as usize];
                    if token.kind != TokenKind::String {
                        return None;
                    }
                    Some((id as usize, input.name(id).name))
                },
            )
        };
        self.stack.truncate(start - 1);
        Value::plain(typ)
    }
}
