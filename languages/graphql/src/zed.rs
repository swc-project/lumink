//! Project concrete token roles without resolving a schema or binding names.

use lumink_core::{Capture, CaptureId};

use crate::parser::{Event, EventKind, Owner, Sink, SyntaxKind};

#[repr(u32)]
#[derive(Clone, Copy)]
enum Kind {
    Comment,
    String,
    Number,
    Float,
    Boolean,
    BuiltinConstant,
    Keyword,
    Operator,
    Bracket,
    Delimiter,
    Special,
    Type,
    BuiltinType,
    Property,
    Variable,
    Parameter,
}

pub(super) const CAPTURE_NAMES: &[&str] = &[
    "comment",
    "string",
    "number",
    "float",
    "boolean",
    "constant.builtin",
    "keyword",
    "operator",
    "punctuation.bracket",
    "punctuation.delimiter",
    "punctuation.special",
    "type",
    "type.builtin",
    "property",
    "variable",
    "parameter",
];

/// Collect Zed syntax captures from a stream of GraphQL events.
#[derive(Default)]
pub struct ZedCaptures(Vec<Capture>);

impl ZedCaptures {
    #[must_use]
    pub fn finish(self) -> Vec<Capture> {
        self.0
    }
}

impl Sink for ZedCaptures {
    fn event(&mut self, event: Event) {
        if let EventKind::Token { kind, owner } = event.kind
            && !event.span.is_empty()
            && let Some(role) = classify(kind, owner)
        {
            self.0.push(Capture {
                range: event.span,
                kind: CaptureId(role as u32),
            });
        }
    }
}

fn classify(token: SyntaxKind, owner: Owner) -> Option<Kind> {
    if owner.kind == SyntaxKind::Name {
        return classify_name(owner.parent?, owner.grandparent);
    }
    if owner.kind == SyntaxKind::DirectiveLocation {
        return Some(Kind::BuiltinType);
    }
    match token {
        SyntaxKind::Comment => Some(Kind::Comment),
        SyntaxKind::String => Some(if owner.parent? == SyntaxKind::Description {
            Kind::Comment
        } else {
            Kind::String
        }),
        SyntaxKind::Int => Some(Kind::Number),
        SyntaxKind::Float => Some(Kind::Float),
        SyntaxKind::TrueKw | SyntaxKind::FalseKw => Some(Kind::Boolean),
        SyntaxKind::NullKw => Some(Kind::BuiltinConstant),
        SyntaxKind::Ident => classify_name(owner.parent?, owner.grandparent),
        SyntaxKind::Dollar if owner.kind == SyntaxKind::Variable => {
            Some(variable_kind(owner.parent?))
        }
        SyntaxKind::At
            if matches!(
                owner.kind,
                SyntaxKind::Directive
                    | SyntaxKind::DirectiveDefinition
                    | SyntaxKind::DirectiveExtension
            ) =>
        {
            Some(Kind::Type)
        }
        SyntaxKind::Equals => Some(Kind::Operator),
        SyntaxKind::Ampersand | SyntaxKind::Pipe | SyntaxKind::Colon => Some(Kind::Delimiter),
        SyntaxKind::Bang | SyntaxKind::Spread => Some(Kind::Special),
        SyntaxKind::LParen
        | SyntaxKind::RParen
        | SyntaxKind::LBrace
        | SyntaxKind::RBrace
        | SyntaxKind::LBracket
        | SyntaxKind::RBracket => Some(Kind::Bracket),
        SyntaxKind::QueryKw
        | SyntaxKind::MutationKw
        | SyntaxKind::SubscriptionKw
        | SyntaxKind::FragmentKw
        | SyntaxKind::OnKw
        | SyntaxKind::SchemaKw
        | SyntaxKind::ScalarKw
        | SyntaxKind::TypeKw
        | SyntaxKind::InterfaceKw
        | SyntaxKind::ImplementsKw
        | SyntaxKind::UnionKw
        | SyntaxKind::EnumKw
        | SyntaxKind::InputKw
        | SyntaxKind::DirectiveKw
        | SyntaxKind::RepeatableKw
        | SyntaxKind::ExtendKw
        | SyntaxKind::Location => Some(Kind::Keyword),
        _ => None,
    }
}

fn classify_name(context: SyntaxKind, outer: Option<SyntaxKind>) -> Option<Kind> {
    match context {
        SyntaxKind::NamedType
        | SyntaxKind::ScalarTypeDefinition
        | SyntaxKind::ObjectTypeDefinition
        | SyntaxKind::InterfaceTypeDefinition
        | SyntaxKind::UnionTypeDefinition
        | SyntaxKind::EnumTypeDefinition
        | SyntaxKind::InputObjectTypeDefinition
        | SyntaxKind::ScalarTypeExtension
        | SyntaxKind::ObjectTypeExtension
        | SyntaxKind::InterfaceTypeExtension
        | SyntaxKind::UnionTypeExtension
        | SyntaxKind::EnumTypeExtension
        | SyntaxKind::InputObjectTypeExtension
        | SyntaxKind::Directive
        | SyntaxKind::DirectiveDefinition
        | SyntaxKind::DirectiveExtension => Some(Kind::Type),
        SyntaxKind::Field
        | SyntaxKind::Alias
        | SyntaxKind::ObjectField
        | SyntaxKind::FieldDefinition
        | SyntaxKind::EnumValue => Some(Kind::Property),
        SyntaxKind::Argument => Some(Kind::Parameter),
        SyntaxKind::InputValueDefinition => match outer? {
            SyntaxKind::ArgumentsDefinition => Some(Kind::Parameter),
            SyntaxKind::InputFieldsDefinition => Some(Kind::Property),
            _ => None,
        },
        SyntaxKind::Variable => Some(variable_kind(outer?)),
        SyntaxKind::OperationDefinition | SyntaxKind::FragmentName => Some(Kind::Variable),
        _ => None,
    }
}

fn variable_kind(parent: SyntaxKind) -> Kind {
    match parent {
        SyntaxKind::VariableDefinition => Kind::Parameter,
        _ => Kind::Variable,
    }
}
