//! Benchmark-only adapter for the reference 0.0.10 arena AST. Read roles
//! and regions from the typed nodes. Only scan the gaps for source tokens
//! omitted by the AST (punctuation, comments and keywords).

use super::adapter::ReferenceParser;
use lumink::ByteRange;
use lumink::graphql::{
    GraphqlError,
    parser::{Event, EventKind, EventSink, Owner, Region, SyntaxKind as K},
};
use reference::ast::*;

pub struct Arena(pub Option<reference::Allocator>);

impl ReferenceParser for Arena {
    fn parse(&mut self, source: &str, sink: &mut impl EventSink) -> Result<(), GraphqlError> {
        let len = u32::try_from(source.len()).map_err(|_| GraphqlError::SourceTooLarge)?;
        if let Some(arena) = &mut self.0 {
            project(arena, source, len, sink);
            arena.reset();
        } else {
            project(&reference::Allocator::default(), source, len, sink);
        }
        Ok(())
    }
}

fn project(arena: &reference::Allocator, source: &str, len: u32, sink: &mut impl EventSink) {
    let parsed = reference::Parser::new(arena, source).parse();
    let mut walker = Walker {
        source,
        sink,
        pos: 0,
        context: K::Document,
    };
    for definition in &parsed.document().definitions {
        walker.definition(definition);
    }
    walker.gap(len);
}

struct Walker<'a, S> {
    source: &'a str,
    sink: &'a mut S,
    pos: u32,
    context: K,
}

impl<S: EventSink> Walker<'_, S> {
    fn boundary(&mut self, kind: EventKind) {
        self.sink.emit(Event {
            kind,
            range: ByteRange {
                start: self.pos,
                end: self.pos,
            },
        });
    }

    fn group(
        &mut self,
        span: Span,
        context: K,
        region: Option<Region>,
        visit: impl FnOnce(&mut Self),
    ) {
        self.gap(span.start);
        if let Some(r) = region {
            self.boundary(EventKind::Start(r));
        }
        let parent = std::mem::replace(&mut self.context, context);
        visit(self);
        self.gap(span.end);
        self.context = parent;
        if let Some(r) = region {
            self.boundary(EventKind::End(r));
        }
    }

    fn emit(&mut self, span: Span, kind: K, owner: Owner) {
        self.sink.emit(Event {
            kind: EventKind::Token { kind, owner },
            range: ByteRange {
                start: span.start,
                end: span.end,
            },
        });
        self.pos = span.end;
    }

    fn token(&mut self, span: Span, kind: K, owner: Owner) {
        self.gap(span.start);
        self.emit(span, kind, owner);
    }

    fn gap(&mut self, until: u32) {
        let bytes = self.source.as_bytes();
        let mut i = self.pos as usize;
        let end = until as usize;
        while i < end {
            let start = i;
            let byte = bytes[i];
            i += 1;
            let mut owner = Owner::new(self.context);
            let kind = match byte {
                b'\r' | b'\n' | b' ' | b'\t' => continue,
                0xef if bytes[start..].starts_with(b"\xef\xbb\xbf") => {
                    i += 2;
                    continue;
                }
                b'#' => {
                    while i < end && !matches!(bytes[i], b'\n' | b'\r') {
                        i += 1;
                    }
                    K::Comment
                }
                b'.' => {
                    i += 2;
                    K::Spread
                }
                b'@' => {
                    owner = Owner::new(K::Directive);
                    K::At
                }
                b':' if self.context == K::ObjectValue => {
                    owner = Owner::new(K::ObjectField);
                    K::Colon
                }
                b'a'..=b'z' => {
                    while i < end && bytes[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                    if self.context == K::RootOperationTypeDefinition {
                        owner = owner.child(K::OperationType);
                    }
                    K::keyword(&self.source[start..i]).expect("unhandled AST name")
                }
                _ => K::punctuation(byte).expect("unhandled AST punctuation"),
            };
            self.emit(Span::new(start as u32, i as u32), kind, owner);
        }
        self.pos = until;
    }

    fn name(&mut self, name: &Name<'_>, context: K) {
        self.token(name.span, K::Ident, Owner::new(context).child(K::Name));
    }

    fn description(&mut self, description: Option<&StringValue<'_>>) {
        if let Some(description) = description {
            self.token(
                description.span,
                K::String,
                Owner::new(K::Description).child(K::StringValue),
            );
        }
    }

    fn definition(&mut self, node: &Definition<'_>) {
        use Definition as D;
        let mut span = node.span();
        let (description, region) = match node {
            D::Operation(d) => (&d.description, None),
            D::Fragment(d) => (&d.description, Some(Region::Fragment)),
            D::Directive(d) => (&d.description, None),
            D::Schema(d) => (&d.description, None),
            D::ScalarType(d) => (&d.description, None),
            D::UnionType(d) => (&d.description, None),
            D::EnumType(d) => (&d.description, Some(Region::Enum)),
            D::ObjectType(d) => (&d.description, Some(Region::CompositeType)),
            D::InterfaceType(d) => (&d.description, Some(Region::CompositeType)),
            D::InputObjectType(d) => (&d.description, Some(Region::CompositeType)),
            D::ObjectTypeExtension(_)
            | D::InterfaceTypeExtension(_)
            | D::InputObjectTypeExtension(_) => (&None, Some(Region::CompositeType)),
            D::EnumTypeExtension(_) => (&None, Some(Region::Enum)),
            _ => (&None, None),
        };
        if let Some(desc) = description {
            self.description(Some(desc));
            let mut pos = desc.span.end as usize;
            let bytes = self.source.as_bytes();
            while pos < span.end as usize {
                match bytes[pos] {
                    b' ' | b'\r' | b'\n' | b'\t' | b',' => pos += 1,
                    b'#' => {
                        while pos < bytes.len() && !matches!(bytes[pos], b'\r' | b'\n') {
                            pos += 1;
                        }
                    }
                    _ => break,
                }
            }
            span.start = pos as u32;
        }

        self.group(span, K::Document, region, |w| match node {
            D::Operation(d) => {
                if let Some(name) = &d.name {
                    w.name(name, K::OperationDefinition);
                }
                w.variables(d.variable_definitions.as_ref());
                w.directives(&d.directives);
                w.selection_set(d.selection_set.as_deref());
            }
            D::Fragment(d) => {
                w.token(
                    d.name.span,
                    K::Ident,
                    Owner::new(K::FragmentDefinition)
                        .child(K::FragmentName)
                        .child(K::Name),
                );
                w.variables(d.variable_definitions.as_ref());
                w.name(&d.type_condition.named_type.name, K::NamedType);
                w.directives(&d.directives);
                w.selection_set(d.selection_set.as_deref());
            }
            D::Directive(d) => {
                w.name(&d.name, K::DirectiveDefinition);
                w.argument_definitions(d.arguments.as_ref());
                w.directives(&d.directives);
                w.context = K::DirectiveLocations;
                for location in &d.locations {
                    w.token(
                        location.span,
                        K::keyword(location.name).unwrap(),
                        Owner::new(K::DirectiveLocation),
                    );
                }
            }
            D::DirectiveExtension(d) => {
                w.name(&d.name, K::DirectiveDefinition);
                w.directives(&d.directives);
            }
            D::Schema(d) => w.schema(&d.directives, &d.root_operations),
            D::SchemaExtension(d) => w.schema(&d.directives, &d.root_operations),
            D::ScalarType(d) => w.scalar(&d.name, &d.directives),
            D::ScalarTypeExtension(d) => w.scalar(&d.name, &d.directives),
            D::ObjectType(d) => w.composite(
                &d.name,
                d.implements.as_ref(),
                &d.directives,
                d.fields.as_ref(),
            ),
            D::ObjectTypeExtension(d) => w.composite(
                &d.name,
                d.implements.as_ref(),
                &d.directives,
                d.fields.as_ref(),
            ),
            D::InterfaceType(d) => w.composite(
                &d.name,
                d.implements.as_ref(),
                &d.directives,
                d.fields.as_ref(),
            ),
            D::InterfaceTypeExtension(d) => w.composite(
                &d.name,
                d.implements.as_ref(),
                &d.directives,
                d.fields.as_ref(),
            ),
            D::EnumType(d) => w.enumeration(&d.name, &d.directives, d.values.as_ref()),
            D::EnumTypeExtension(d) => w.enumeration(&d.name, &d.directives, d.values.as_ref()),
            D::UnionType(d) => w.union(&d.name, &d.directives, d.members.as_ref()),
            D::UnionTypeExtension(d) => w.union(&d.name, &d.directives, d.members.as_ref()),
            D::InputObjectType(d) => w.input(&d.name, &d.directives, d.fields.as_ref()),
            D::InputObjectTypeExtension(d) => w.input(&d.name, &d.directives, d.fields.as_ref()),
        });
    }

    fn selection_set(&mut self, selection: Option<&SelectionSet<'_>>) {
        let Some(selection) = selection else { return };
        self.group(
            selection.span,
            K::SelectionSet,
            Some(Region::SelectionSet),
            |w| {
                for item in &selection.selections {
                    match item {
                        Selection::Field(f) => {
                            if let Some(alias) = &f.alias {
                                w.name(alias, K::Alias);
                            }
                            w.name(&f.name, K::Field);
                            w.arguments(f.arguments.as_ref());
                            w.directives(&f.directives);
                            w.selection_set(f.selection_set.as_deref());
                        }
                        Selection::FragmentSpread(f) => {
                            w.name(&f.name, K::FragmentName);
                            w.arguments(f.arguments.as_ref());
                            w.directives(&f.directives);
                        }
                        Selection::InlineFragment(f) => {
                            if let Some(condition) = &f.type_condition {
                                w.name(&condition.named_type.name, K::NamedType);
                            }
                            w.directives(&f.directives);
                            w.selection_set(f.selection_set.as_deref());
                        }
                    }
                }
            },
        );
    }

    fn directives(&mut self, directives: &[Directive<'_>]) {
        for d in directives {
            self.name(&d.name, K::Directive);
            self.arguments(d.arguments.as_ref());
        }
    }

    fn arguments(&mut self, args: Option<&Arguments<'_>>) {
        let Some(args) = args else { return };
        self.group(args.span, K::Arguments, Some(Region::Arguments), |w| {
            for arg in &args.items {
                w.name(&arg.name, K::Argument);
                if let Some(value) = &arg.value {
                    w.value(value);
                }
            }
        });
    }

    fn variables(&mut self, vars: Option<&VariableDefinitions<'_>>) {
        let Some(vars) = vars else { return };
        self.group(vars.span, K::VariableDefinitions, None, |w| {
            for item in &vars.items {
                w.group(
                    item.span,
                    K::VariableDefinition,
                    Some(Region::VariableDefinition),
                    |w| {
                        w.description(item.description.as_deref());
                        w.variable(&item.variable, true);
                        w.ty(item.ty.as_ref());
                        if let Some(default) = &item.default_value {
                            w.value(&default.value);
                        }
                        w.directives(&item.directives);
                    },
                );
            }
        });
    }

    fn variable(&mut self, var: &Variable<'_>, definition: bool) {
        let context = if definition {
            K::VariableDefinition
        } else {
            K::Value
        };
        self.group(
            var.span,
            context,
            Some(Region::Variable { definition }),
            |w| {
                let owner = Owner::new(context).child(K::Variable);
                w.emit(
                    Span::new(var.span.start, var.span.start + 1),
                    K::Dollar,
                    owner,
                );
                w.token(var.name.span, K::Ident, owner.child(K::Name));
            },
        );
    }

    fn ty(&mut self, ty: Option<&Type<'_>>) {
        let Some(ty) = ty else { return };
        let span = ty.span();
        let inner = if let Type::NonNull(n) = ty { &n.ty } else { ty };
        match inner {
            Type::Named(n) => self.name(&n.name, K::NamedType),
            Type::List(list) => self.group(span, K::ListType, Some(Region::ListType), |w| {
                w.ty(Some(&list.ty))
            }),
            _ => unreachable!("invalid type"),
        }
    }

    fn value(&mut self, value: &Value<'_>) {
        let owner = Owner::new(K::Value);
        match value {
            Value::Variable(v) => self.variable(v, false),
            Value::Int(v) => self.token(v.span, K::Int, owner),
            Value::Float(v) => self.token(v.span, K::Float, owner),
            Value::String(v) => self.token(v.span, K::String, owner.child(K::StringValue)),
            Value::Boolean(v) => {
                self.token(v.span, if v.value { K::TrueKw } else { K::FalseKw }, owner)
            }
            Value::Null(v) => self.token(v.span, K::NullKw, owner),
            Value::Enum(v) => self.name(&v.name, K::EnumValue),
            Value::List(v) => self.group(v.span, K::ListValue, Some(Region::ListValue), |w| {
                for item in &v.values {
                    w.value(item);
                }
            }),
            Value::Object(v) => {
                self.group(v.span, K::ObjectValue, Some(Region::ObjectValue), |w| {
                    for field in &v.fields {
                        w.name(&field.name, K::ObjectField);
                        if let Some(value) = &field.value {
                            w.value(value);
                        }
                    }
                })
            }
            Value::Missing(_) => unreachable!("invalid value"),
        }
    }

    fn schema(&mut self, directives: &[Directive<'_>], roots: &[RootOperationTypeDefinition<'_>]) {
        self.directives(directives);
        for root in roots {
            self.group(root.span, K::RootOperationTypeDefinition, None, |w| {
                w.name(&root.named_type.name, K::NamedType);
            });
        }
    }

    fn scalar(&mut self, name: &Name<'_>, directives: &[Directive<'_>]) {
        self.name(name, K::ScalarTypeDefinition);
        self.directives(directives);
    }

    fn composite(
        &mut self,
        name: &Name<'_>,
        interfaces: Option<&ImplementsInterfaces<'_>>,
        directives: &[Directive<'_>],
        fields: Option<&FieldsDefinition<'_>>,
    ) {
        self.name(name, K::ObjectTypeDefinition);
        if let Some(interfaces) = interfaces {
            for ty in &interfaces.interfaces {
                self.name(&ty.name, K::NamedType);
            }
        }
        self.directives(directives);
        let Some(fields) = fields else { return };
        let region = Region::Fields {
            implements: interfaces.is_some(),
        };
        self.group(fields.span, K::FieldsDefinition, Some(region), |w| {
            for field in &fields.fields {
                w.description(field.description.as_deref());
                w.name(&field.name, K::FieldDefinition);
                w.argument_definitions(field.arguments.as_ref());
                w.ty(field.ty.as_ref());
                w.directives(&field.directives);
            }
        });
    }

    fn argument_definitions(&mut self, args: Option<&ArgumentsDefinition<'_>>) {
        let Some(args) = args else { return };
        self.group(args.span, K::ArgumentsDefinition, None, |w| {
            for arg in &args.items {
                w.group(
                    arg.span,
                    K::InputValueDefinition,
                    Some(Region::ArgumentDefinition),
                    |w| {
                        w.input_value(arg, K::ArgumentsDefinition);
                    },
                );
            }
        });
    }

    fn input_value(&mut self, field: &InputValueDefinition<'_>, context: K) {
        self.description(field.description.as_deref());
        self.token(
            field.name.span,
            K::Ident,
            Owner::new(context)
                .child(K::InputValueDefinition)
                .child(K::Name),
        );
        self.ty(field.ty.as_ref());
        if let Some(default) = &field.default_value {
            self.value(&default.value);
        }
        self.directives(&field.directives);
    }

    fn enumeration(
        &mut self,
        name: &Name<'_>,
        directives: &[Directive<'_>],
        values: Option<&EnumValuesDefinition<'_>>,
    ) {
        self.name(name, K::EnumTypeDefinition);
        self.directives(directives);
        let Some(values) = values else { return };
        self.group(
            values.span,
            K::EnumValuesDefinition,
            Some(Region::Fields { implements: false }),
            |w| {
                for value in &values.values {
                    w.description(value.description.as_deref());
                    w.name(&value.value.name, K::EnumValue);
                    w.directives(&value.directives);
                }
            },
        );
    }

    fn union(
        &mut self,
        name: &Name<'_>,
        directives: &[Directive<'_>],
        members: Option<&UnionMemberTypes<'_>>,
    ) {
        self.name(name, K::UnionTypeDefinition);
        self.directives(directives);
        if let Some(members) = members {
            for member in &members.members {
                self.name(&member.name, K::NamedType);
            }
        }
    }

    fn input(
        &mut self,
        name: &Name<'_>,
        directives: &[Directive<'_>],
        fields: Option<&InputFieldsDefinition<'_>>,
    ) {
        self.name(name, K::InputObjectTypeDefinition);
        self.directives(directives);
        let Some(fields) = fields else { return };
        self.group(
            fields.span,
            K::InputFieldsDefinition,
            Some(Region::Fields { implements: false }),
            |w| {
                for field in &fields.fields {
                    w.input_value(field, K::InputFieldsDefinition);
                }
            },
        );
    }
}
