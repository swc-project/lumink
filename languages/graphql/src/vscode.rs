//! Project syntax into the official source.graphql scope vocabulary.

use lumink_core::{ByteRange, TokenStreams, VscodeSyntax, VscodeSyntaxBuilder};

use crate::{
    GraphqlError,
    parser::{self, Event, EventKind, EventSink, Owner, Region, SyntaxKind as K},
};

type Scopes = &'static [&'static str];

/// Collect VS Code TextMate scope stacks for a single source document.
pub struct VscodeScopes<'source> {
    source: &'source str,
    // Reserve parent layers before their children. Only unfinished layers
    // need stack entries until the parser supplies the closing byte offset.
    layers: Vec<(ByteRange, Scopes)>,
    open: Vec<usize>,
    at: Option<usize>,
}

pub(super) fn collect(source: &str) -> Result<TokenStreams, GraphqlError> {
    let mut scopes = VscodeScopes::new(source)?;
    parser::parse(source, &mut scopes)?;
    Ok(TokenStreams::Vscode {
        syntax: scopes.finish()?,
        semantic: Vec::new(),
    })
}

impl Region {
    fn scopes(self) -> Scopes {
        match self {
            Self::SelectionSet => &["meta.selectionset.graphql"],
            Self::Arguments => &["meta.arguments.graphql"],
            Self::VariableDefinition | Self::ArgumentDefinition => &["meta.variables.graphql"],
            Self::ListType => &["meta.type.list.graphql"],
            Self::ListValue => &["meta.listvalues.graphql"],
            Self::ObjectValue => &["meta.objectvalues.graphql"],
            Self::Fragment => &["meta.fragment.graphql"],
            Self::Enum => &["meta.enum.graphql"],
            Self::CompositeType => &["meta.type.interface.graphql"],
            Self::Fields { .. } => &["meta.type.object.graphql"],
            Self::Variable { definition: true } => &["variable.parameter.graphql"],
            Self::Variable { definition: false } => &["variable.graphql"],
        }
    }
}

impl EventSink for VscodeScopes<'_> {
    fn emit(&mut self, event: Event) {
        let span = event.range;
        match event.kind {
            EventKind::Start(region) => {
                let start = self.region_span(region, span);
                self.open.push(self.layers.len());
                self.layers.push((start, region.scopes()));
            }
            EventKind::End(_) => {
                if let Some(index) = self.open.pop() {
                    self.layers[index].0.end = span.end;
                }
            }
            EventKind::Token { kind, owner } => {
                if kind == K::At {
                    // A comment or comma can separate @ from its name.
                    // Reserve the earlier position until we know the owner.
                    self.at = Some(self.layers.len());
                    self.layers.push((span, &[]));
                } else if !matches!(kind, K::Comment | K::Comma)
                    && let Some(at) = self.at.take()
                    && owner.kind == K::Name
                    && matches!(owner.parent, Some(K::Directive | K::DirectiveDefinition))
                {
                    self.directive(at, span);
                }
                self.token(kind, span, event.text(self.source), owner);
            }
            EventKind::Error(_) => {}
        }
    }
}

impl<'source> VscodeScopes<'source> {
    /// Events must refer to byte ranges in this exact source.
    ///
    /// # Errors
    ///
    /// Returns [`GraphqlError::SourceTooLarge`] if the source length exceeds
    /// the range of 32-bit byte offsets.
    pub fn new(source: &'source str) -> Result<Self, GraphqlError> {
        let len = u32::try_from(source.len()).map_err(|_| GraphqlError::SourceTooLarge)?;
        let mut scopes = Self {
            source,
            layers: Vec::new(),
            open: Vec::new(),
            at: None,
        };
        scopes.layer((0..len).into(), &["source.graphql"]);
        Ok(scopes)
    }

    /// Materialize scope stacks after all regions have closed.
    pub fn finish(self) -> Result<VscodeSyntax, GraphqlError> {
        let builder: VscodeSyntaxBuilder = self.layers.into_iter().collect();
        builder.finish(self.source).map_err(GraphqlError::Syntax)
    }

    fn token(&mut self, kind: K, span: ByteRange, text: &str, owner: Owner) {
        if owner.kind == K::DirectiveLocation {
            self.layer(span, &["support.type.location.graphql"]);
            return;
        }
        if owner.kind == K::Name {
            let scope = name_scopes(owner, text);
            let span = if matches!(owner.parent, Some(K::EnumValue | K::EnumValueDefinition)) {
                self.leading(span)
            } else {
                span
            };
            self.layer(span, scope);
            return;
        }
        let scope: Scopes = match kind {
            K::Dollar | K::At => &[],
            K::Comment => {
                let whole = self.leading(span);
                self.layer(whole, &["comment.line.graphql.js"]);
                self.layer(
                    (whole.start..span.start).into(),
                    &["punctuation.whitespace.comment.leading.graphql"],
                );
                return;
            }
            K::String => {
                self.string(span, text, owner.parent == Some(K::Description));
                return;
            }
            K::Int | K::Float => &["constant.numeric.float.graphql"],
            K::TrueKw | K::FalseKw => &["constant.language.boolean.graphql"],
            K::NullKw => &["constant.language.null.graphql"],
            K::Equals => &["punctuation.assignment.graphql"],
            K::Colon => {
                if owner.kind == K::ObjectField {
                    &["punctuation.graphql"]
                } else {
                    &["punctuation.colon.graphql"]
                }
            }
            K::Comma => match owner.kind {
                K::VariableDefinitions | K::ArgumentsDefinition => {
                    &["meta.variables.graphql", "punctuation.comma.graphql"]
                }
                K::ObjectValue | K::ListValue => &[],
                _ => &["punctuation.comma.graphql"],
            },
            K::Bang => &["keyword.operator.nulltype.graphql"],
            K::Ampersand => &["keyword.operator.logical.graphql"],
            K::Pipe if owner.kind == K::DirectiveLocations => &[],
            K::Pipe => &["punctuation.or.graphql"],
            K::Spread => &["keyword.operator.spread.graphql"],
            K::LBrace | K::RBrace => {
                if owner.kind == K::ObjectValue {
                    &["meta.brace.curly.graphql"]
                } else {
                    &["punctuation.operation.graphql"]
                }
            }
            K::LParen | K::RParen => {
                if owner.kind == K::Arguments {
                    &["meta.brace.round.directive.graphql"]
                } else {
                    &["meta.brace.round.graphql"]
                }
            }
            K::LBracket | K::RBracket => &["meta.brace.square.graphql"],
            K::QueryKw | K::MutationKw | K::SubscriptionKw
                if owner.parent == Some(K::RootOperationTypeDefinition) =>
            {
                &["variable.arguments.graphql"]
            }
            K::QueryKw | K::MutationKw | K::SubscriptionKw => &["keyword.operation.graphql"],
            K::FragmentKw => &["keyword.fragment.graphql"],
            K::OnKw => &["keyword.on.graphql"],
            K::ScalarKw => &["keyword.scalar.graphql"],
            K::EnumKw => &["keyword.enum.graphql"],
            K::InterfaceKw => &["keyword.interface.graphql"],
            K::InputKw => &["keyword.input.graphql"],
            K::UnionKw => &["keyword.union.graphql"],
            K::SchemaKw => &["keyword.schema.graphql"],
            K::DirectiveKw => &["keyword.directive.graphql"],
            K::RepeatableKw => &["keyword.repeatable.graphql"],
            K::ImplementsKw => &["keyword.implements.graphql"],
            K::TypeKw | K::ExtendKw => &["keyword.type.graphql"],
            _ => &[],
        };
        self.layer(span, scope);
    }

    fn region_span(&self, region: Region, span: ByteRange) -> ByteRange {
        match region {
            Region::Variable { .. } | Region::Fields { implements: true } => span,
            _ => self.leading(span),
        }
    }

    fn directive(&mut self, index: usize, name: ByteRange) {
        const DIRECTIVE: Scopes = &["entity.name.function.directive.graphql"];
        let (at, scopes) = &mut self.layers[index];
        *scopes = DIRECTIVE;
        let gap = &self.source.as_bytes()[at.end as usize..name.start as usize];
        if gap.iter().all(|byte| matches!(byte, b' ' | b'\t')) {
            at.end = name.end;
        } else {
            self.layer(name, DIRECTIVE);
        }
    }

    fn layer(&mut self, range: ByteRange, scopes: Scopes) {
        if !scopes.is_empty() && !range.is_empty() {
            self.layers.push((range, scopes));
        }
    }

    fn leading(&self, span: ByteRange) -> ByteRange {
        let bytes = self.source.as_bytes();
        let mut start = span.start as usize;
        while start > 0 && matches!(bytes[start - 1], b' ' | b'\t') {
            start -= 1;
        }
        (start as u32..span.end).into()
    }

    fn string(&mut self, span: ByteRange, raw: &str, description: bool) {
        let triple = raw.starts_with("\"\"\"");
        if description {
            self.layer(
                span,
                if triple {
                    &["comment.block.documentation.graphql"]
                } else {
                    &["comment.line.documentation.graphql"]
                },
            );
            if !triple && raw.starts_with('"') {
                self.layer(
                    (span.start..span.start + 1).into(),
                    &["punctuation.whitespace.comment.leading.graphql"],
                );
            }
            return;
        }
        self.layer(
            span,
            if triple {
                &["string.quoted.triple.graphql"]
            } else {
                &["string.quoted.double.graphql"]
            },
        );
        let width = if triple { 3 } else { 1 };
        if raw.starts_with('"') {
            self.layer(
                (span.start..(span.start + width).min(span.end)).into(),
                &["punctuation.definition.string.begin.graphql"],
            );
        }
        let closed = if triple {
            raw.len() >= 6 && raw.ends_with("\"\"\"")
        } else {
            raw.len() >= 2 && raw.ends_with('"')
        };
        let text = raw.as_bytes();
        let mut offset = 0;
        while offset + 1 < text.len() {
            if text[offset] != b'\\' {
                offset += 1;
                continue;
            }
            let mut end = offset + 2;
            let escaped = if triple {
                if text[offset + 1..].starts_with(b"\"\"\"") {
                    end = offset + 4;
                    true
                } else {
                    false
                }
            } else if text[offset + 1] == b'u' {
                if text
                    .get(end..end + 4)
                    .is_some_and(|digits| digits.iter().all(u8::is_ascii_hexdigit))
                {
                    end += 4;
                    true
                } else {
                    false
                }
            } else {
                matches!(
                    text[offset + 1],
                    b'/' | b'\'' | b'"' | b'\\' | b'n' | b'r' | b't' | b'b' | b'f'
                )
            };
            if escaped {
                self.layer(
                    (span.start + offset as u32..span.start + end as u32).into(),
                    &["constant.character.escape.graphql"],
                );
            }
            offset = end;
        }
        if closed {
            self.layer(
                (span.end - width..span.end).into(),
                &["punctuation.definition.string.end.graphql"],
            );
        }
    }
}

fn name_scopes(owner: Owner, text: &str) -> Scopes {
    let Some(context) = owner.parent else {
        return &[];
    };
    match context {
        K::Variable | K::Directive | K::DirectiveDefinition => &[],
        K::NamedType => {
            if matches!(text, "Int" | "Float" | "String" | "Boolean" | "ID") {
                &["support.type.builtin.graphql"]
            } else {
                &["support.type.graphql"]
            }
        }
        K::ScalarTypeDefinition | K::ScalarTypeExtension => &["entity.scalar.graphql"],
        K::EnumTypeDefinition | K::EnumTypeExtension => &["support.type.enum.graphql"],
        K::ObjectTypeDefinition
        | K::InterfaceTypeDefinition
        | K::InputObjectTypeDefinition
        | K::UnionTypeDefinition
        | K::ObjectTypeExtension
        | K::InterfaceTypeExtension
        | K::InputObjectTypeExtension
        | K::UnionTypeExtension => &["support.type.graphql"],
        K::FragmentName => {
            if owner.grandparent == Some(K::FragmentDefinition) {
                &["entity.name.fragment.graphql"]
            } else {
                &["variable.fragment.graphql"]
            }
        }
        K::OperationDefinition => &["entity.name.function.graphql"],
        K::Field | K::FieldDefinition => &["variable.graphql"],
        K::Alias => &["string.unquoted.alias.graphql"],
        K::Argument => &["variable.parameter.graphql"],
        K::InputValueDefinition => {
            if owner.grandparent == Some(K::InputFieldsDefinition) {
                &["variable.graphql"]
            } else {
                &["variable.parameter.graphql"]
            }
        }
        K::ObjectField => &["constant.object.key.graphql", "string.unquoted.graphql"],
        K::EnumValue | K::EnumValueDefinition => &["constant.character.enum.graphql"],
        K::DirectiveLocation => &["support.type.location.graphql"],
        _ => &[],
    }
}
