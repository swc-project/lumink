//! Assign token kinds and modifiers once lexical references are bound.

use crate::parser::{Binding, Group, Role, span_text};

use super::{Bindings, Kind, NO_NAME, Name, Origin, Symbol, core};

const DECLARATION: u32 = 1;
const READONLY: u32 = 2;
const LABEL: u32 = 4;
const CONSTRUCTOR: u32 = 8;
const ANNOTATION: u32 = 16;
const STATIC: u32 = 32;
const INSTANCE: u32 = 64;
const IMPORT_PREFIX: u32 = 128;
const WILDCARD: u32 = 256;

fn classify(binding: Binding) -> (Kind, u32) {
    match binding {
        Binding::Class | Binding::Mixin | Binding::Extension => (Kind::Class, 0),
        Binding::Enum => (Kind::Enum, 0),
        Binding::TypeAlias => (Kind::Type, 0),
        Binding::TypeParameter => (Kind::TypeParameter, 0),
        Binding::EnumMember => (Kind::EnumMember, 0),
        Binding::Function => (Kind::Function, 0),
        Binding::ConstructorType => (Kind::Class, CONSTRUCTOR),
        Binding::Constructor => (Kind::Method, CONSTRUCTOR),
        Binding::Method | Binding::Operator => (Kind::Method, 0),
        Binding::Accessor => (Kind::Property, 0),
        Binding::Parameter | Binding::SuperParameter => (Kind::Parameter, 0),
        Binding::Field { .. } => (Kind::Property, 0),
        Binding::Variable { readonly } => (Kind::Variable, if readonly { READONLY } else { 0 }),
        Binding::Label => (Kind::Label, 0),
        Binding::Import => (Kind::Variable, IMPORT_PREFIX),
    }
}

impl Bindings<'_> {
    fn annotation(binding: Binding) -> (Kind, u32) {
        match binding {
            Binding::Import => classify(binding),
            Binding::Field { readonly: true } => (Kind::Property, ANNOTATION | STATIC),
            Binding::Variable { readonly: true } => (Kind::Property, ANNOTATION | READONLY),
            Binding::Class | Binding::Enum | Binding::EnumMember => {
                let (kind, flags) = classify(binding);
                (kind, flags | ANNOTATION)
            }
            _ => (Kind::Annotation, 0),
        }
    }

    fn member_flag(name: &Name) -> u32 {
        if name.origin == Origin::Static {
            STATIC
        } else {
            INSTANCE
        }
    }

    fn reference_kind(&self, symbol: Symbol) -> (Kind, u32) {
        let declaration = &self.names[symbol.index as usize];
        match symbol.binding {
            Binding::Variable { .. } if declaration.scope == 0 => (Kind::Property, 0),
            Binding::Method | Binding::Field { .. } | Binding::Accessor => {
                let (kind, _) = classify(symbol.binding);
                (kind, Self::member_flag(declaration))
            }
            _ => classify(symbol.binding),
        }
    }

    fn named_constructor(&self, name: &Name, owner: Option<Symbol>) -> bool {
        let Some(selector) = self.names.get(name.previous as usize) else {
            return false;
        };
        if !selector.invoked {
            return false;
        }
        let member = span_text(self.source, selector.span);
        if member == "new" {
            return true;
        }
        if let Some(ty) = owner {
            return self
                .body(ty)
                .is_some_and(|scope| self.constructors.contains(&(scope, member)));
        }
        // A static method is selected on the raw class, not on C<T>.
        name.generic || core::constructor(span_text(self.source, name.span), member)
    }

    fn is_prefixed_type(&self, name: &Name) -> bool {
        let prefix = &self.names[name.link as usize];
        span_text(self.source, name.span).starts_with(|c: char| c.is_ascii_uppercase())
            && self
                .bound(prefix)
                .is_some_and(|s| s.binding == Binding::Import)
    }

    fn selector_role(&self, name: &Name) -> Option<(Kind, u32)> {
        match name.origin {
            Origin::Shorthand => return self.qualified(name, self.local_type(name.link)?),
            Origin::Instance => return Some(Self::selector(name, INSTANCE)),
            Origin::Qualified => {}
            _ => return None,
        }
        let owner = &self.names[name.link as usize];
        if let Some(symbol) = self.bound(owner) {
            return self.qualified(name, symbol);
        }
        if !matches!(name.role, Role::Method | Role::Property) {
            return None;
        }
        if owner.origin == Origin::Qualified && self.is_prefixed_type(owner) {
            return self
                .named_constructor(owner, None)
                .then_some((Kind::Method, CONSTRUCTOR));
        }
        if owner.origin != Origin::Lexical {
            return Some(Self::selector(name, INSTANCE));
        }
        let ty = span_text(self.source, owner.span);
        if !self.imports.contains(ty) {
            return None;
        }
        let member = span_text(self.source, name.span);
        if member == "new" || core::constructor(ty, member) || owner.generic && name.invoked {
            Some((Kind::Method, CONSTRUCTOR))
        } else {
            Some(Self::selector(name, STATIC))
        }
    }

    fn qualified(&self, name: &Name, mut receiver: Symbol) -> Option<(Kind, u32)> {
        let text = span_text(self.source, name.span);
        if receiver.binding == Binding::TypeAlias {
            receiver = self.local_type(self.names[receiver.index as usize].link)?;
        }
        let declaration = &self.names[receiver.index as usize];
        match receiver.binding {
            Binding::Import => {
                if matches!(name.role, Role::Method | Role::Property)
                    && (name.invoked || self.named_constructor(name, None))
                    && text.starts_with(|c: char| c.is_ascii_uppercase())
                {
                    return Some((Kind::Class, CONSTRUCTOR));
                }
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
            Binding::Class | Binding::Enum | Binding::Extension => {
                let body = self.body(receiver)?;
                if receiver.binding == Binding::Enum && text == "values" {
                    return Some((Kind::Property, STATIC));
                }
                if name.role == Role::AnnotationMember {
                    let target = self.symbol(body, text)?;
                    return Some(Self::annotation(target.binding));
                }
                if text == "new" || self.constructors.contains(&(body, text)) {
                    return Some((Kind::Method, CONSTRUCTOR));
                }
                let target = self.symbol(body, text)?;
                if target.binding == Binding::EnumMember
                    || self.names[target.index as usize].origin == Origin::Static
                {
                    return Some(self.reference_kind(target));
                }
            }
            Binding::Variable { .. }
            | Binding::Parameter
            | Binding::Field { .. }
            | Binding::Accessor
                if matches!(name.role, Role::Property | Role::Method) =>
            {
                // A getter or field returning a function is still a property.
                if declaration.link != NO_NAME
                    && let Some(owner) = self.local_type(declaration.link)
                    && let Some(body) = self.body(owner)
                    && let Some(target) = self.member(body, text)
                    && matches!(
                        target.binding,
                        Binding::Method | Binding::Field { .. } | Binding::Accessor
                    )
                    && self.names[target.index as usize].origin != Origin::Static
                {
                    return Some(self.reference_kind(target));
                }
                return Some(Self::selector(name, INSTANCE));
            }
            _ => {}
        }
        None
    }

    fn selector(name: &Name, flags: u32) -> (Kind, u32) {
        let kind = if name.role == Role::Method {
            Kind::Method
        } else {
            Kind::Property
        };
        (kind, flags)
    }

    fn declaration(&self, name: &Name, binding: Binding) -> (Kind, u32) {
        if name.origin == Origin::Wildcard {
            let kind = if binding == Binding::Parameter {
                Kind::Parameter
            } else {
                Kind::Variable
            };
            return (kind, DECLARATION | WILDCARD);
        }
        // The analyzer treats these two owners as references to the
        // enclosing type. Only the suffix declares a constructor name.
        if binding == Binding::ConstructorType {
            match self.scopes[name.scope as usize].group {
                Some(Group::TypeBody(Binding::Enum)) => return (Kind::Enum, 0),
                Some(Group::TypeBody(Binding::Extension)) => return (Kind::Class, 0),
                _ => {}
            }
        }
        let scope = &self.scopes[name.scope as usize];
        match binding {
            Binding::Import
            | Binding::Mixin
            | Binding::Enum
            | Binding::TypeAlias
            | Binding::EnumMember => return classify(binding),
            Binding::Extension if name.origin == Origin::Extension => return (Kind::Class, 0),
            Binding::Function if scope.parent == 0 => {
                return (Kind::Function, DECLARATION | STATIC);
            }
            Binding::Parameter if name.origin == Origin::FieldFormal => {
                return (Kind::Variable, INSTANCE);
            }
            Binding::Method | Binding::Operator | Binding::Accessor => {
                let (kind, _) = classify(binding);
                return (kind, DECLARATION | Self::member_flag(name));
            }
            Binding::Field { .. } if scope.group == Some(Group::RecordType) => {
                return (Kind::Property, DECLARATION | READONLY);
            }
            Binding::Field { .. }
                if scope.group == Some(Group::TypeBody(Binding::Extension))
                    && name.origin != Origin::Static =>
            {
                return (Kind::Parameter, DECLARATION);
            }
            Binding::Field { .. } => {
                return (Kind::Variable, DECLARATION | Self::member_flag(name));
            }
            Binding::Variable { .. } if name.scope == 0 => return (Kind::Variable, DECLARATION),
            _ => {}
        }
        let (kind, modifiers) = classify(binding);
        (kind, modifiers | DECLARATION)
    }

    pub(super) fn resolve_name(&mut self, index: usize) -> Option<(Kind, u32)> {
        let name = &self.names[index];
        let fallback = match name.role {
            Role::Declaration(binding) => return Some(self.declaration(name, binding)),
            Role::Label if name.origin == Origin::RecordLabel => return Some((Kind::Parameter, 0)),
            Role::Label => return Some((Kind::Parameter, LABEL)),
            Role::JumpTarget => return Some((Kind::Label, 0)),
            Role::PatternField => return Some((Kind::Property, INSTANCE)),
            Role::InitializerField => return Some((Kind::Variable, INSTANCE)),
            // A type from another library cannot refer to a local namesake.
            Role::Type if name.origin == Origin::Qualified => (Kind::Type, 0),
            Role::Method => (Kind::Method, 0),
            Role::Property => (Kind::Property, 0),
            Role::ConstructorTarget => (Kind::Method, CONSTRUCTOR),
            Role::AnnotationMember => (Kind::Annotation, 0),
            Role::Value if name.origin == Origin::Library => return Some((Kind::Namespace, 0)),
            Role::Value if name.origin == Origin::Wildcard => {
                return Some((Kind::Variable, DECLARATION | WILDCARD));
            }
            Role::Value if name.origin == Origin::CoreCombinator => {
                // The analyzer uses the top-level variable in a show/hide list
                // and its getter when the constant is referenced as metadata.
                return Some(match span_text(self.source, name.span) {
                    "override" => (Kind::Variable, DECLARATION),
                    _ => (Kind::Class, 0),
                });
            }
            role => return self.resolve_reference(index, role),
        };
        Some(self.selector_role(name).unwrap_or(fallback))
    }

    fn resolve_reference(&mut self, index: usize, role: Role) -> Option<(Kind, u32)> {
        let name = &self.names[index];
        let text = span_text(self.source, name.span);
        let symbol = match role {
            Role::Type | Role::Superclass => self.bound(name),
            _ => self.reference(name, text),
        };
        if let Some(symbol) = symbol {
            let kind = if role == Role::Annotation {
                Self::annotation(symbol.binding)
            } else if matches!(
                symbol.binding,
                Binding::Class | Binding::Extension | Binding::Enum
            ) && (name.invoked || self.named_constructor(name, Some(symbol)))
            {
                (Kind::Class, CONSTRUCTOR)
            } else {
                self.reference_kind(symbol)
            };
            // Only selectors consume an earlier reference's binding.
            if name.previous != NO_NAME {
                self.names[index].link = symbol.index;
            }
            return Some(kind);
        }
        if role == Role::Annotation {
            return Some(
                if matches!(text, "override" | "pragma") && self.imports.contains(text) {
                    (core::kind(text), ANNOTATION)
                } else {
                    (Kind::Annotation, 0)
                },
            );
        }
        if role == Role::Value && text == "values" {
            let mut scope = name.scope as usize;
            while scope != 0 {
                let parent = &self.scopes[scope];
                if parent.group == Some(Group::TypeBody(Binding::Enum)) {
                    return Some((Kind::Property, STATIC));
                }
                scope = parent.parent;
            }
        }
        Some(match role {
            Role::Type | Role::Superclass | Role::Value if self.imports.contains(text) => {
                let flags = if name.invoked || self.named_constructor(name, None) {
                    CONSTRUCTOR
                } else {
                    0
                };
                (core::kind(text), flags)
            }
            Role::Call => (Kind::Function, 0),
            Role::Type | Role::Superclass => (Kind::Type, 0),
            Role::ThisMember => (Kind::Property, INSTANCE),
            _ => return None,
        })
    }
}
