use lumink_core::{ByteRange, TokenStreams, VscodeSyntax};

use crate::{
    GraphqlError,
    parser::{self, Event, EventKind, Owner, Region, Sink, SyntaxKind as K},
};
use scope_ids::{Builder, Scopes, scopes};

lumink_scope_macros::scope_catalog!(crate::vscode);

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
    parser::parse_with(source, &mut scopes);
    Ok(TokenStreams::Vscode {
        syntax: scopes.finish()?,
        semantic: Vec::new(),
    })
}

fn region_scopes(region: Region) -> Scopes {
    match region {
        Region::SelectionSet => scopes!("meta.selectionset.graphql"),
        Region::Arguments => scopes!("meta.arguments.graphql"),
        Region::VariableDefinition | Region::ArgumentDefinition => {
            scopes!("meta.variables.graphql")
        }
        Region::ListType => scopes!("meta.type.list.graphql"),
        Region::ListValue => scopes!("meta.listvalues.graphql"),
        Region::ObjectValue => scopes!("meta.objectvalues.graphql"),
        Region::Fragment => scopes!("meta.fragment.graphql"),
        Region::Enum => scopes!("meta.enum.graphql"),
        Region::CompositeType => scopes!("meta.type.interface.graphql"),
        Region::Fields { .. } => scopes!("meta.type.object.graphql"),
        Region::Variable { definition: true } => scopes!("variable.parameter.graphql"),
        Region::Variable { definition: false } => scopes!("variable.graphql"),
    }
}

impl Sink for VscodeScopes<'_> {
    #[inline]
    fn event(&mut self, event: Event) {
        let span = event.span;
        match event.kind {
            EventKind::Start(region) => self.start(region, span),
            EventKind::End(_) => {
                if let Some(index) = self.open.pop() {
                    self.layers[index].0.end = span.end;
                }
            }
            EventKind::Token { kind, owner } => self.token(kind, span, owner),
            EventKind::Error(_) => {}
        }
    }
}

impl<'source> VscodeScopes<'source> {
    /// All events must refer to this exact input. Returns
    /// [`GraphqlError::SourceTooLarge`] if byte offsets would exceed `u32`.
    pub fn new(source: &'source str) -> Result<Self, GraphqlError> {
        let len = u32::try_from(source.len()).map_err(|_| GraphqlError::SourceTooLarge)?;
        let mut scopes = Self {
            source,
            layers: Vec::new(),
            open: Vec::new(),
            at: None,
        };
        scopes.layer((0..len).into(), scopes!("source.graphql"));
        Ok(scopes)
    }

    /// Materialize scope stacks after all regions have closed.
    pub fn finish(self) -> Result<VscodeSyntax, GraphqlError> {
        let builder: Builder = self.layers.into_iter().collect();
        builder.finish(self.source).map_err(GraphqlError::Syntax)
    }

    fn token(&mut self, kind: K, span: ByteRange, owner: Owner) {
        if kind == K::At {
            // A comment or comma can separate @ from its name.
            // Reserve the earlier position until we know the owner.
            self.at = Some(self.layers.len());
            self.layers.push((span, scopes!()));
        } else if !matches!(kind, K::Comment | K::Comma)
            && let Some(at) = self.at.take()
            && owner.kind == K::Name
            && matches!(
                owner.parent,
                Some(K::Directive | K::DirectiveDefinition | K::DirectiveExtension)
            )
        {
            self.directive(at, span);
        }
        let text = parser::span_text(self.source, span);
        if owner.kind == K::DirectiveLocation {
            self.layer(span, scopes!("support.type.location.graphql"));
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
            K::Dollar | K::At => scopes!(),
            K::Comment => {
                let whole = self.leading(span);
                self.layer(whole, scopes!("comment.line.graphql.js"));
                self.layer(
                    (whole.start..span.start).into(),
                    scopes!("punctuation.whitespace.comment.leading.graphql"),
                );
                return;
            }
            K::String => {
                self.string(span, text, owner.parent == Some(K::Description));
                return;
            }
            K::Int | K::Float => scopes!("constant.numeric.float.graphql"),
            K::TrueKw | K::FalseKw => scopes!("constant.language.boolean.graphql"),
            K::NullKw => scopes!("constant.language.null.graphql"),
            K::Equals => scopes!("punctuation.assignment.graphql"),
            K::Colon => {
                if owner.kind == K::ObjectField {
                    scopes!("punctuation.graphql")
                } else {
                    scopes!("punctuation.colon.graphql")
                }
            }
            K::Comma => match owner.kind {
                K::VariableDefinitions | K::ArgumentsDefinition => {
                    scopes!("meta.variables.graphql", "punctuation.comma.graphql")
                }
                K::Directive if self.open.is_empty() => scopes!(),
                K::ObjectValue | K::ListValue => scopes!(),
                _ => scopes!("punctuation.comma.graphql"),
            },
            K::Bang => scopes!("keyword.operator.nulltype.graphql"),
            K::Ampersand => scopes!("keyword.operator.logical.graphql"),
            K::Pipe if owner.kind == K::DirectiveLocations => scopes!(),
            K::Pipe => scopes!("punctuation.or.graphql"),
            K::Spread => scopes!("keyword.operator.spread.graphql"),
            K::LBrace | K::RBrace => {
                if owner.kind == K::ObjectValue {
                    scopes!("meta.brace.curly.graphql")
                } else {
                    scopes!("punctuation.operation.graphql")
                }
            }
            K::LParen | K::RParen => {
                if owner.kind == K::Arguments {
                    scopes!("meta.brace.round.directive.graphql")
                } else {
                    scopes!("meta.brace.round.graphql")
                }
            }
            K::LBracket | K::RBracket => scopes!("meta.brace.square.graphql"),
            K::QueryKw | K::MutationKw | K::SubscriptionKw
                if owner.parent == Some(K::RootOperationTypeDefinition) =>
            {
                scopes!("variable.arguments.graphql")
            }
            K::QueryKw | K::MutationKw | K::SubscriptionKw => {
                scopes!("keyword.operation.graphql")
            }
            K::FragmentKw => scopes!("keyword.fragment.graphql"),
            K::OnKw => scopes!("keyword.on.graphql"),
            K::ScalarKw => scopes!("keyword.scalar.graphql"),
            K::EnumKw => scopes!("keyword.enum.graphql"),
            K::InterfaceKw => scopes!("keyword.interface.graphql"),
            K::InputKw => scopes!("keyword.input.graphql"),
            K::UnionKw => scopes!("keyword.union.graphql"),
            K::SchemaKw => scopes!("keyword.schema.graphql"),
            K::DirectiveKw => scopes!("keyword.directive.graphql"),
            K::RepeatableKw => scopes!("keyword.repeatable.graphql"),
            K::ImplementsKw => scopes!("keyword.implements.graphql"),
            K::TypeKw | K::ExtendKw => scopes!("keyword.type.graphql"),
            _ => scopes!(),
        };
        self.layer(span, scope);
    }

    fn start(&mut self, region: Region, span: ByteRange) {
        let start = self.region_span(region, span);
        self.open.push(self.layers.len());
        self.layers.push((start, region_scopes(region)));
    }

    fn region_span(&self, region: Region, span: ByteRange) -> ByteRange {
        if matches!(
            region,
            Region::Variable { .. } | Region::Fields { implements: true }
        ) {
            return span;
        }
        let leading = self.leading(span);
        // A bare spread consumes the space before its selection set.
        if region == Region::SelectionSet
            && self.source.as_bytes()[..leading.start as usize].ends_with(b"...")
        {
            return span;
        }
        leading
    }

    fn directive(&mut self, index: usize, name: ByteRange) {
        const DIRECTIVE: Scopes = scopes!("entity.name.function.directive.graphql");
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
                    scopes!("comment.block.documentation.graphql")
                } else {
                    scopes!("comment.line.documentation.graphql")
                },
            );
            if !triple && raw.starts_with('"') {
                self.layer(
                    (span.start..span.start + 1).into(),
                    scopes!("punctuation.whitespace.comment.leading.graphql"),
                );
            }
            return;
        }
        self.layer(
            span,
            if triple {
                scopes!("string.quoted.triple.graphql")
            } else {
                scopes!("string.quoted.double.graphql")
            },
        );
        let width = if triple { 3 } else { 1 };
        if raw.starts_with('"') {
            self.layer(
                (span.start..(span.start + width).min(span.end)).into(),
                scopes!("punctuation.definition.string.begin.graphql"),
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
                    scopes!("constant.character.escape.graphql"),
                );
            }
            offset = end;
        }
        if closed {
            self.layer(
                (span.end - width..span.end).into(),
                scopes!("punctuation.definition.string.end.graphql"),
            );
        }
    }
}

fn name_scopes(owner: Owner, text: &str) -> Scopes {
    let Some(context) = owner.parent else {
        return scopes!();
    };
    match context {
        K::Variable | K::Directive | K::DirectiveDefinition | K::DirectiveExtension => scopes!(),
        K::NamedType => {
            if matches!(text, "Int" | "Float" | "String" | "Boolean" | "ID") {
                scopes!("support.type.builtin.graphql")
            } else {
                scopes!("support.type.graphql")
            }
        }
        K::ScalarTypeDefinition | K::ScalarTypeExtension => scopes!("entity.scalar.graphql"),
        K::EnumTypeDefinition | K::EnumTypeExtension => scopes!("support.type.enum.graphql"),
        K::ObjectTypeDefinition
        | K::InterfaceTypeDefinition
        | K::InputObjectTypeDefinition
        | K::UnionTypeDefinition
        | K::ObjectTypeExtension
        | K::InterfaceTypeExtension
        | K::InputObjectTypeExtension
        | K::UnionTypeExtension => scopes!("support.type.graphql"),
        K::FragmentName => {
            if owner.grandparent == Some(K::FragmentDefinition) {
                scopes!("entity.name.fragment.graphql")
            } else {
                scopes!("variable.fragment.graphql")
            }
        }
        K::OperationDefinition => scopes!("entity.name.function.graphql"),
        K::Field | K::FieldDefinition => scopes!("variable.graphql"),
        K::Alias => scopes!("string.unquoted.alias.graphql"),
        K::Argument => scopes!("variable.parameter.graphql"),
        K::InputValueDefinition => {
            if owner.grandparent == Some(K::InputFieldsDefinition) {
                scopes!("variable.graphql")
            } else {
                scopes!("variable.parameter.graphql")
            }
        }
        K::ObjectField => scopes!("constant.object.key.graphql", "string.unquoted.graphql"),
        K::EnumValue | K::EnumValueDefinition => scopes!("constant.character.enum.graphql"),
        K::DirectiveLocation => scopes!("support.type.location.graphql"),
        _ => scopes!(),
    }
}
