//! Project each non-empty leaf once. Structural events never need a sort
//! or an overlap repair pass.

use lumink_core::{Capture, CaptureId, InvalidOutput, VscodeSyntax};
use scope_ids::{Builder, Scopes, scopes};

lumink_scope_macros::scope_catalog!(crate::syntax);

use crate::parser::{Binding, Event, EventKind, Role, Sink};

macro_rules! styles {
    ($($name:ident => $capture:literal, $scope:expr;)*) => {
        #[derive(Clone, Copy)]
        enum Style { $($name,)* }
        pub(super) const CAPTURES: &[&str] = &[$($capture,)*];
        impl Style {
            fn scopes(self) -> Scopes {
                const SCOPES: &[Scopes] = &[$($scope,)*];
                SCOPES[self as usize]
            }
        }
    }
}

styles! {
    Keyword => "keyword", scopes!("keyword.control.dart");
    Boolean => "boolean", scopes!("constant.language.boolean.dart");
    Null => "constant.builtin", scopes!("constant.language.null.dart");
    Number => "number", scopes!("constant.numeric.dart");
    String => "string", scopes!("string.quoted.dart");
    Escape => "string.escape", scopes!("constant.character.escape.dart");
    Interpolation => "punctuation.special", scopes!("punctuation.section.interpolation.dart");
    Comment => "comment", scopes!("comment.line.double-slash.dart");
    BlockComment => "comment.block", scopes!("comment.block.dart");
    Documentation => "comment.doc", scopes!("comment.block.documentation.dart");
    Operator => "operator", scopes!("keyword.operator.dart");
    Bracket => "punctuation.bracket", scopes!("punctuation.section.dart");
    Delimiter => "punctuation.delimiter", scopes!("punctuation.separator.dart");
    Type => "type", scopes!("entity.name.type.dart");
    Parameter => "variable.parameter", scopes!("variable.parameter.dart");
    Function => "function", scopes!("entity.name.function.dart");
    Method => "function.method", scopes!("entity.name.function.method.dart");
    Property => "property", scopes!("variable.other.property.dart");
    Variable => "variable", scopes!("variable.other.dart");
    Label => "label", scopes!("entity.name.label.dart");
    Annotation => "attribute", scopes!("storage.type.annotation.dart");
    Constant => "constant", scopes!("constant.other.dart");
    Error => "error", scopes!("invalid.illegal.dart");
}

fn style(kind: EventKind) -> Style {
    match kind {
        EventKind::Keyword => Style::Keyword,
        EventKind::Boolean => Style::Boolean,
        EventKind::Null => Style::Null,
        EventKind::Number => Style::Number,
        EventKind::String => Style::String,
        EventKind::Escape => Style::Escape,
        EventKind::Interpolation => Style::Interpolation,
        EventKind::Comment {
            documentation: true,
            ..
        } => Style::Documentation,
        EventKind::Comment { block: true, .. } => Style::BlockComment,
        EventKind::Comment { .. } => Style::Comment,
        EventKind::Operator => Style::Operator,
        EventKind::Bracket => Style::Bracket,
        EventKind::Delimiter => Style::Delimiter,
        EventKind::Name(role) => match role {
            Role::Type | Role::Superclass => Style::Type,
            Role::Value | Role::InitializerField => Style::Variable,
            Role::Call => Style::Function,
            Role::Method => Style::Method,
            Role::ThisMember | Role::Property | Role::ConstructorTarget => Style::Property,
            Role::Label | Role::JumpTarget | Role::PatternField => Style::Label,
            Role::Annotation | Role::AnnotationMember => Style::Annotation,
            Role::Declaration(binding) => match binding {
                Binding::Class
                | Binding::Enum
                | Binding::Mixin
                | Binding::Extension
                | Binding::TypeAlias
                | Binding::TypeParameter
                | Binding::ConstructorType
                | Binding::Constructor => Style::Type,
                Binding::Parameter | Binding::SuperParameter => Style::Parameter,
                Binding::Function => Style::Function,
                Binding::Method => Style::Method,
                Binding::Operator => Style::Operator,
                Binding::Accessor | Binding::Field { .. } => Style::Property,
                Binding::Variable { .. } | Binding::Import => Style::Variable,
                Binding::Label => Style::Label,
                Binding::EnumMember => Style::Constant,
            },
        },
        EventKind::Error | EventKind::Begin(_) | EventKind::End(_) => Style::Error,
    }
}

#[derive(Default)]
pub(super) struct Zed(pub(super) Vec<Capture>);

impl Sink for Zed {
    fn reserve(&mut self, tokens: usize) {
        self.0.reserve_exact(tokens);
    }

    fn wants_markers(&self) -> bool {
        false
    }

    #[inline]
    fn event(&mut self, event: Event) {
        self.0.push(Capture {
            range: event.span,
            kind: CaptureId(style(event.kind) as u32),
        });
    }
}

pub(super) struct Vscode(Builder);

impl Vscode {
    pub(super) fn new(source: &str) -> Self {
        let mut builder = Builder::new();
        builder.push_layer((0..source.len() as u32).into(), scopes!("source.dart"));
        Self(builder)
    }

    pub(super) fn finish(self, source: &str) -> Result<VscodeSyntax, InvalidOutput> {
        self.0.finish(source)
    }
}

impl Sink for Vscode {
    fn reserve(&mut self, tokens: usize) {
        self.0.reserve_layers(tokens);
    }

    fn wants_markers(&self) -> bool {
        false
    }

    #[inline]
    fn event(&mut self, event: Event) {
        self.0.push_layer(event.span, style(event.kind).scopes());
    }
}
