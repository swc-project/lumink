//! Project concrete token roles without resolving a schema or binding names.

use apollo_parser::{SyntaxKind, SyntaxNode};
use lumink_core::{ByteRange, Capture, CaptureId};

use crate::walk::{self, Owner};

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

pub(super) fn collect(root: &SyntaxNode) -> Vec<Capture> {
    let mut captures = Vec::new();
    walk::project(root, &mut captures);
    captures
}

impl walk::Projection for Vec<Capture> {
    fn token(&mut self, kind: SyntaxKind, span: ByteRange, _: &str, owner: Owner) {
        if !span.is_empty()
            && let Some(role) = classify(kind, owner)
        {
            self.push(Capture {
                range: span,
                kind: CaptureId(role as u32),
            });
        }
    }
}

fn classify(token: SyntaxKind, owner: Owner) -> Option<Kind> {
    if owner.kind == SyntaxKind::NAME {
        return classify_name(owner.parent?, owner.grandparent);
    }
    if owner.kind == SyntaxKind::DIRECTIVE_LOCATION {
        return Some(Kind::BuiltinType);
    }
    match token {
        SyntaxKind::COMMENT => Some(Kind::Comment),
        SyntaxKind::STRING => Some(if owner.parent? == SyntaxKind::DESCRIPTION {
            Kind::Comment
        } else {
            Kind::String
        }),
        SyntaxKind::INT => Some(Kind::Number),
        SyntaxKind::FLOAT => Some(Kind::Float),
        SyntaxKind::true_KW | SyntaxKind::false_KW => Some(Kind::Boolean),
        SyntaxKind::null_KW => Some(Kind::BuiltinConstant),
        SyntaxKind::IDENT => classify_name(owner.parent?, owner.grandparent),
        SyntaxKind::DOLLAR if owner.kind == SyntaxKind::VARIABLE => {
            Some(variable_kind(owner.parent?))
        }
        SyntaxKind::AT
            if matches!(
                owner.kind,
                SyntaxKind::DIRECTIVE | SyntaxKind::DIRECTIVE_DEFINITION
            ) =>
        {
            Some(Kind::Type)
        }
        SyntaxKind::EQ => Some(Kind::Operator),
        SyntaxKind::AMP | SyntaxKind::PIPE | SyntaxKind::COLON => Some(Kind::Delimiter),
        SyntaxKind::BANG | SyntaxKind::SPREAD => Some(Kind::Special),
        SyntaxKind::L_PAREN
        | SyntaxKind::R_PAREN
        | SyntaxKind::L_CURLY
        | SyntaxKind::R_CURLY
        | SyntaxKind::L_BRACK
        | SyntaxKind::R_BRACK => Some(Kind::Bracket),
        kind if kind.is_keyword() => Some(Kind::Keyword),
        _ => None,
    }
}

fn classify_name(context: SyntaxKind, outer: Option<SyntaxKind>) -> Option<Kind> {
    match context {
        SyntaxKind::NAMED_TYPE
        | SyntaxKind::SCALAR_TYPE_DEFINITION
        | SyntaxKind::OBJECT_TYPE_DEFINITION
        | SyntaxKind::INTERFACE_TYPE_DEFINITION
        | SyntaxKind::UNION_TYPE_DEFINITION
        | SyntaxKind::ENUM_TYPE_DEFINITION
        | SyntaxKind::INPUT_OBJECT_TYPE_DEFINITION
        | SyntaxKind::SCALAR_TYPE_EXTENSION
        | SyntaxKind::OBJECT_TYPE_EXTENSION
        | SyntaxKind::INTERFACE_TYPE_EXTENSION
        | SyntaxKind::UNION_TYPE_EXTENSION
        | SyntaxKind::ENUM_TYPE_EXTENSION
        | SyntaxKind::INPUT_OBJECT_TYPE_EXTENSION
        | SyntaxKind::DIRECTIVE
        | SyntaxKind::DIRECTIVE_DEFINITION => Some(Kind::Type),
        SyntaxKind::FIELD
        | SyntaxKind::ALIAS
        | SyntaxKind::OBJECT_FIELD
        | SyntaxKind::FIELD_DEFINITION
        | SyntaxKind::ENUM_VALUE => Some(Kind::Property),
        SyntaxKind::ARGUMENT => Some(Kind::Parameter),
        SyntaxKind::INPUT_VALUE_DEFINITION => match outer? {
            SyntaxKind::ARGUMENTS_DEFINITION => Some(Kind::Parameter),
            SyntaxKind::INPUT_FIELDS_DEFINITION => Some(Kind::Property),
            _ => None,
        },
        SyntaxKind::VARIABLE => Some(variable_kind(outer?)),
        SyntaxKind::OPERATION_DEFINITION | SyntaxKind::FRAGMENT_NAME => Some(Kind::Variable),
        _ => None,
    }
}

fn variable_kind(parent: SyntaxKind) -> Kind {
    match parent {
        SyntaxKind::VARIABLE_DEFINITION => Kind::Parameter,
        _ => Kind::Variable,
    }
}
