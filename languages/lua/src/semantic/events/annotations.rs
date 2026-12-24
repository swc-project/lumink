//! Reduce annotation types into the same value graph as Lua expressions.
//! Only names and unresolved forward references survive a comment group.

use super::*;
use lumink_parser_lua::doc::{Cast, Event, EventKind as E, Key as DocKey, Name as N, Target, Type};
use values::Index;

#[derive(Default)]
pub(super) struct Annotations<'a> {
    names: BTreeMap<&'a str, ValueId>,
    generics: BTreeSet<&'a str>,
    references: Vec<(usize, Span)>,
    types: Vec<ValueId>,
    info: docs::Info<'a>,
    continuation: Option<Span>,
    description: bool,
}

impl<'a> Events<'a> {
    pub fn annotation(&mut self, event: Event) {
        let span = event.span;
        let name = || span_text(self.source, span);
        // IDs refer to the LuaLS legend in the parent module.
        let (kind, modifiers) = match event.kind {
            E::Comment { prefix } | E::LongComment { prefix } => {
                self.finish_line();
                self.docs.description = false;
                let long = matches!(event.kind, E::LongComment { .. });
                if !long && prefix == span.end {
                    self.docs.continuation = Some(span);
                } else {
                    self.comment((span.start..prefix).into(), long);
                }
                return;
            }
            E::Type(ty) => {
                return self.docs.reduce(ty, span, self.source, &mut self.collector);
            }
            E::Tag => {
                self.docs.description = name() != "@diagnostic";
                if name() == "@meta" {
                    self.collector.docs.meta = true;
                }
                (15, DOCUMENTATION)
            }
            E::Continuation | E::ProseMarker => (15, DOCUMENTATION),
            E::Name(role @ (N::Class | N::Alias | N::Enum)) => {
                let values = &mut self.collector.values;
                let table = values.table();
                let id = *self.docs.names.entry(name()).or_insert(table);
                if id != table {
                    values.copy(table, id);
                }
                if role == N::Class {
                    self.docs.info.class = Some(id);
                    (2, DECLARATION)
                } else {
                    (14, 0)
                }
            }
            E::Name(N::Field | N::ObjectField) => (9, DECLARATION),
            E::Name(N::Parameter | N::Return | N::FunctionReturn) => (7, 0),
            E::Name(N::FunctionParameter) | E::Vararg => (7, DECLARATION),
            E::Name(N::Generic) => {
                self.docs.generics.insert(name());
                (1, MODIFICATION)
            }
            E::Name(N::Base) | E::See => (2, 0),
            E::Name(N::Type) => {
                self.docs.references.push((self.tokens.len(), span));
                (1, if name() == "self" { READONLY } else { 0 })
            }
            E::Name(N::Cast) => (8, 0),
            E::Name(N::Meta) => (0, 0),
            E::Name(N::Operator) => (21, 0),
            E::Name(N::Attribute) => (14, 0),
            E::Name(N::Diagnostic) | E::Function | E::Modifier => (15, 0),
            E::Async => (15, ASYNC),
            E::CastBlock => return self.fill_gaps(span, 15),
            E::Name(N::DiagnosticCode) => (11, STATIC),
            E::String => (18, STATIC),
            E::Template(literal) => {
                self.docs.references.push((self.tokens.len(), literal));
                (18, ABSTRACT)
            }
            E::Module => (18, DEFAULT_LIBRARY),
            E::Version => (10, 0),
            E::Description if self.docs.description => (17, 0),
            E::Flags => (22, 0),
            _ => return,
        };
        self.tokens.push(SemanticToken {
            range: span,
            kind: TokenTypeId(kind),
            modifiers,
        });
    }

    // An outer comment or cast also covers the punctuation between its
    // children. Emit just the uncovered pieces, never overlapping tokens.
    fn fill_gaps(&mut self, span: Span, kind: u32) {
        let mut end = span.end;
        let gap = |tokens: &mut Vec<SemanticToken>, start, end| {
            if start < end {
                tokens.push(SemanticToken {
                    range: (start..end).into(),
                    kind: TokenTypeId(kind),
                    modifiers: 0,
                });
            }
        };
        for i in (0..self.tokens.len()).rev() {
            let inner = self.tokens[i].range;
            if inner.start >= span.end {
                continue;
            }
            if inner.start < span.start {
                break;
            }
            gap(&mut self.tokens, inner.end, end);
            end = inner.start;
        }
        gap(&mut self.tokens, span.start, end);
    }

    fn finish_line(&mut self) {
        if let Some(span) = self.docs.continuation.take() {
            self.fill_gaps(span, 17);
        }
    }

    pub fn end_annotations(&mut self, owner: Option<u32>, inline: bool) {
        debug_assert!(self.docs.types.is_empty());
        self.finish_line();
        // Generics are scoped to the entire group and may follow a use.
        if !self.docs.generics.is_empty() {
            for &(index, name) in &self.docs.references {
                let token = &mut self.tokens[index];
                let name = span_text(self.source, name).trim_matches('`');
                if self.docs.generics.contains(name) {
                    token.kind = TokenTypeId(1);
                    token.modifiers = MODIFICATION;
                }
            }
            self.docs.generics.clear();
        }
        self.docs.references.clear();
        let mut info = std::mem::take(&mut self.docs.info);
        if inline {
            if let (Some(end), Some(value)) = (owner, info.asserted.take()) {
                // Named members have already been reduced by their token.
                // Other expressions are reduced after trailing comments.
                if self.collector.occurrences.last().is_some_and(|o| {
                    o.range.end == end && matches!(o.role, Some(Role::Field { .. }))
                }) {
                    self.assert_operand(end, value);
                } else {
                    self.assertion = Some((end, value));
                }
                return;
            }
            self.inline = owner.map(|position| (position, info));
        } else if let Some(position) = owner {
            self.collector.docs.owners.insert(position, info);
        }
    }
}

impl<'a> Annotations<'a> {
    fn reduce(&mut self, ty: Type, span: Span, source: &'a str, collector: &mut Collector<'a>) {
        let values = &mut collector.values;
        let text = |s: Span| span_text(source, s);
        let value = match ty {
            Type::Named if text(span) == "function" => {
                let result = values.unknown();
                values.function(result)
            }
            Type::Named => *self
                .names
                .entry(text(span))
                .or_insert_with(|| values.unknown()),
            Type::Unknown => values.unknown(),
            Type::Object => values.table(),
            Type::Array => {
                let table = values.table();
                values.write_index(table, Index::Number, self.pop());
                table
            }
            Type::Function {
                returns: 1,
                variadic: false,
            } => values.function(self.pop()),
            Type::Function { returns, variadic } => {
                let start = self.types.len() - returns as usize;
                let first = values.unknown();
                values.results(first, &self.types[start..], variadic);
                self.types.truncate(start);
                values.function(first)
            }
            Type::Member(key) => {
                let item = self.pop();
                let object = *self.types.last().expect("object below member");
                write(values, object, key, source, item);
                return;
            }
            Type::Union(count) => {
                // A single join avoids propagating every preceding alternative
                // through each successive prefix of a wide union.
                let union = values.unknown();
                for _ in 0..count {
                    values.copy(self.pop(), union);
                }
                union
            }
            Type::Apply(to) => {
                let value = self.pop();
                let info = &mut self.info;
                match to {
                    Target::Base => {
                        if let Some(class) = info.class {
                            values.copy(value, class);
                        }
                    }
                    Target::Alias(name) => values.copy(value, self.names[text(name)]),
                    Target::Field(key) => {
                        if let Some(class) = info.class {
                            write(values, class, key, source, value);
                        }
                    }
                    Target::Parameter(name) => {
                        info.params.insert(text(name), value);
                    }
                    Target::Vararg => info.vararg = Some(value),
                    Target::Return | Target::VariadicReturn => {
                        info.returns.push(value);
                        info.variadic_return = to == Target::VariadicReturn;
                    }
                    // An unfinished assertion must not erase the old type.
                    Target::As | Target::Cast(..) if span.start == span.end => {}
                    Target::As => info.asserted = Some(value),
                    Target::Overload => info.overloads.push(value),
                    Target::Call => {
                        if let Some(class) = info.class {
                            values.callable(class, value);
                        }
                    }
                    Target::Cast(name, mode) => collector.cast(text(name), mode, value),
                    Target::Local => info.types.push(value),
                    Target::Discard => {}
                }
                return;
            }
        };
        self.types.push(value);
    }

    fn pop(&mut self) -> ValueId {
        self.types.pop().expect("balanced annotation type events")
    }
}

impl<'a> Collector<'a> {
    fn cast(&mut self, name: &'a str, mode: Cast, ty: ValueId) {
        // Rebind only subsequent uses in this scope. Removing alternatives
        // from a union would require tracking the types of all alternatives.
        if mode == Cast::Remove || name.contains('.') {
            return;
        }
        let (id, _) = self.lookup(name);
        let previous = &self.bindings[id];
        let value = self.values.unknown();
        if previous.class {
            self.values.cast_class(ty, value);
        } else {
            self.values.copy(ty, value);
        }
        if mode == Cast::Add {
            self.values.copy(previous.value, value);
        }
        self.declare(
            name,
            value,
            previous.kind,
            previous.class,
            previous.attribute,
        );
    }
}

fn write<'a>(
    values: &mut Values<'a>,
    object: ValueId,
    key: DocKey,
    source: &'a str,
    value: ValueId,
) {
    let field = match key {
        DocKey::Name(span) => Some(span_text(source, span).into()),
        DocKey::Literal(span) => keys::literal(span_text(source, span)),
        DocKey::Position(n) => Some(FieldKey::Number(n.to_string())),
        DocKey::StringIndex => return values.write_index(object, Index::String, value),
        DocKey::NumberIndex => return values.write_index(object, Index::Number, value),
        DocKey::AnyIndex => return values.write_index(object, Index::Any, value),
        DocKey::Missing => None,
    };
    if let Some(field) = field {
        values.declare(object, field, value);
    }
}
