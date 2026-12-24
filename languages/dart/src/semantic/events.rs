//! Capture declarations and explicit receivers while the parser's context is available.

use crate::parser::{Binding, Event, EventKind, Group, Role, Sink, Span, TokenKind, span_text};

use super::{Bindings, NO_NAME, Name, Origin, Scope, core};

fn introduces_scope(group: Group) -> bool {
    matches!(
        group,
        Group::TypeBody(_)
            | Group::PrimaryBody
            | Group::FunctionFormal
            | Group::Function
            | Group::Block
            | Group::Case
            | Group::Loop
            | Group::Condition
            | Group::Alias
            | Group::RecordType
            | Group::FunctionType
    )
}

// Recognize a direct receiver or the start of a typed initializer. Comments
// between the name, equals sign, dot and selector are transparent.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Tail {
    Other,
    Library,
    Directive,
    Constructor,
    ConstructorDot,
    AliasTarget,
    Bare(u32),
    Dot(u32),
    This,
    ThisDot,
    Instance,
    InstanceDot,
    Extension,
    Declarator,
    Initializer(u32),
    ShorthandDot(u32),
    ElementTypes,
    CollectionStart,
}

impl Tail {
    fn dot(self) -> Self {
        match self {
            Self::Bare(index) => Self::Dot(index),
            Self::Initializer(index) => Self::ShorthandDot(index),
            Self::This => Self::ThisDot,
            Self::Instance => Self::InstanceDot,
            Self::Constructor => Self::ConstructorDot,
            _ => Self::Other,
        }
    }
}

// Explicit literal types supply the receiver in <T>[.name] or <K, V>{.key: .value}.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Elements {
    first: u32,
    value: u32,
}

impl Elements {
    pub(super) const UNKNOWN: Self = Self {
        first: NO_NAME,
        value: NO_NAME,
    };

    fn explicit(names: &[Name], start: u32) -> Self {
        match &names[start as usize..] {
            [name] if name.role == Role::Type => Self {
                first: start,
                value: NO_NAME,
            },
            [key, value] if key.role == Role::Type && value.role == Role::Type && !key.generic => {
                Self {
                    first: start,
                    value: start + 1,
                }
            }
            _ => Self::UNKNOWN,
        }
    }
}

pub(super) enum Context {
    TypeArguments(Tail, u32),
    Collection(Elements),
    Record,
    Arguments,
    Parentheses,
}

impl Sink for Bindings<'_> {
    fn reserve(&mut self, tokens: usize) {
        // Scanner counts track identifier density better than source bytes,
        // especially for documentation-heavy libraries and short test cases.
        self.names.reserve_exact(tokens / 4 + tokens / 8 + 4);
        self.scopes.reserve_exact(tokens / 10 + 4);
        self.scopes.push(Scope::new(0, None));
    }

    #[inline]
    fn token(&mut self, kind: TokenKind, span: Span, assigned: Option<EventKind>) {
        if self.directive.is_some() {
            return self.directive_token(kind, span, assigned);
        }
        match assigned {
            Some(EventKind::Name(role)) => self.name(span, role, Origin::Lexical),
            Some(EventKind::Error) => self.tail = Tail::Other,
            _ => self.leaf(kind, span, assigned),
        }
    }

    #[inline]
    fn event(&mut self, event: Event) {
        if self.directive.is_some() {
            return self.directive_event(event);
        }
        match event.kind {
            EventKind::Begin(group) => self.begin(group),
            EventKind::End(group) => self.end(group),
            _ => self.synthetic(event),
        }
    }
}

impl Bindings<'_> {
    #[cold]
    fn directive_token(&mut self, kind: TokenKind, span: Span, assigned: Option<EventKind>) {
        self.directive_event(kind.event(span, assigned));
    }

    #[cold]
    fn synthetic(&mut self, event: Event) {
        let previous = std::mem::replace(&mut self.tail, Tail::Other);
        match event.kind {
            EventKind::Comment { .. } => self.tail = previous,
            // The parser splits ?. into two tokens in collection shorthand
            // and joins adjacent symbols in operator names.
            EventKind::Operator
                if matches!(previous, Tail::Initializer(_))
                    && span_text(self.source, event.span) == "?" =>
            {
                self.tail = previous
            }
            EventKind::Delimiter => self.tail = previous.dot(),
            EventKind::Name(role) => self.name(event.span, role, Origin::Lexical),
            _ => {}
        }
    }

    #[inline(never)]
    fn leaf(&mut self, kind: TokenKind, span: Span, assigned: Option<EventKind>) {
        self.tail = match kind {
            TokenKind::Number
            | TokenKind::String
            | TokenKind::True
            | TokenKind::False
            | TokenKind::Null
            | TokenKind::Bang
            | TokenKind::Super => Tail::Instance,
            TokenKind::LBracket | TokenKind::LBrace if self.tail == Tail::CollectionStart => {
                Tail::Initializer(self.elements().first)
            }
            TokenKind::RParen
                if matches!(
                    self.scopes[self.current].group,
                    Some(Group::Condition | Group::Loop)
                ) =>
            {
                Tail::Initializer(self.elements().first)
            }
            TokenKind::Eq if self.scopes[self.current].group == Some(Group::Alias) => {
                Tail::AliasTarget
            }
            TokenKind::Eq if self.tail == Tail::Declarator => {
                Tail::Initializer(self.scopes[self.current].declared_type)
            }
            TokenKind::Question if matches!(self.tail, Tail::Initializer(_)) => self.tail,
            TokenKind::OtherOperator if matches!(span_text(self.source, span), "..." | "...?") => {
                self.pending_elements = self.elements();
                Tail::ElementTypes
            }
            TokenKind::NullDot | TokenKind::Cascade | TokenKind::NullCascade => Tail::InstanceDot,
            TokenKind::Static | TokenKind::Semicolon => {
                self.scopes[self.current].static_member = kind == TokenKind::Static;
                Tail::Other
            }
            TokenKind::This => Tail::This,
            TokenKind::InterpolatedName if assigned == Some(EventKind::Keyword) => Tail::This,
            TokenKind::Extension => Tail::Extension,
            TokenKind::Dot => self.tail.dot(),
            TokenKind::Comma => Tail::Initializer(self.elements().first),
            TokenKind::Colon => Tail::Initializer(self.elements().value),
            TokenKind::Identifier
            | TokenKind::Function
            | TokenKind::Type
            | TokenKind::Out
            | TokenKind::Inout
            | TokenKind::Underscore
            | TokenKind::Augment
            | TokenKind::InterpolatedName
                if assigned.is_none() =>
            {
                return self.name(span, Role::Value, Origin::Lexical);
            }
            _ => Tail::Other,
        };
    }

    #[inline(never)]
    fn begin(&mut self, group: Group) {
        let previous = std::mem::replace(&mut self.tail, Tail::Other);
        match group {
            Group::Directive => {
                self.directive = Some(core::Directive::default());
                self.tail = Tail::Directive;
            }
            Group::TypeArguments => {
                if let Tail::Bare(index) = previous {
                    self.names[index as usize].generic = true;
                }
                self.contexts
                    .push(Context::TypeArguments(previous, self.names.len() as u32));
            }
            Group::Arguments => {
                self.contexts.push(Context::Arguments);
                if let Tail::Bare(index) = previous {
                    self.names[index as usize].invoked = true;
                }
            }
            Group::Record => self.contexts.push(Context::Record),
            Group::Parentheses => self.contexts.push(Context::Parentheses),
            Group::Collection => {
                let types = match previous {
                    Tail::ElementTypes => self.pending_elements,
                    _ => Elements::UNKNOWN,
                };
                self.contexts.push(Context::Collection(types));
                self.tail = Tail::CollectionStart;
            }
            Group::Pattern => self.patterns += 1,
            Group::TypedDeclaration => {
                self.scopes[self.current].declared_type = self.names.len() as u32
            }
            _ if introduces_scope(group) => self.enter_scope(group, previous),
            _ => {}
        }
    }

    #[inline(never)]
    fn end(&mut self, group: Group) {
        self.tail = Tail::Other;
        match group {
            Group::TypeArguments => {
                let Some(Context::TypeArguments(owner, start)) = self.contexts.pop() else {
                    unreachable!()
                };
                self.tail = match owner {
                    Tail::Bare(_) | Tail::Constructor => owner,
                    _ => {
                        self.pending_elements = Elements::explicit(&self.names, start);
                        Tail::ElementTypes
                    }
                };
            }
            Group::Arguments | Group::Record | Group::Parentheses | Group::Collection => {
                self.contexts.pop();
                self.tail = Tail::Instance;
            }
            Group::Pattern => self.patterns -= 1,
            Group::TypedDeclaration => self.scopes[self.current].declared_type = NO_NAME,
            _ if introduces_scope(group) => self.current = self.scopes[self.current].parent,
            _ => {}
        }
    }

    #[inline(never)]
    fn directive_event(&mut self, event: Event) {
        if let Some(directive) = &mut self.directive {
            if event.kind == EventKind::End(Group::Directive) {
                self.imports.add(directive);
                if let Some(span) = directive.library {
                    self.name(span, Role::Value, Origin::Library);
                }
                self.directive = None;
            } else if self.tail == Tail::Library {
                if matches!(event.kind, EventKind::Name(_)) {
                    directive.library.get_or_insert(event.span).end = event.span.end;
                }
            } else if event.kind == EventKind::Keyword
                && span_text(self.source, event.span) == "library"
                && self.tail == Tail::Directive
            {
                self.tail = Tail::Library;
            } else if directive.event(event.kind, span_text(self.source, event.span)) {
                self.name(event.span, Role::Value, Origin::CoreCombinator);
            } else if let EventKind::Name(role @ Role::Declaration(Binding::Import)) = event.kind {
                self.name(event.span, role, Origin::Lexical);
            }
            if self.tail == Tail::Directive {
                self.tail = Tail::Other;
            }
        }
    }

    fn enter_scope(&mut self, group: Group, previous: Tail) {
        self.scopes.push(Scope::new(self.current, Some(group)));
        self.current = self.scopes.len() - 1;
        if let Group::TypeBody(binding) = group
            && let Some(owner) = self.names.last_mut()
            && owner.role == Role::Declaration(binding)
            && owner.link == NO_NAME
        {
            owner.link = self.current as u32;
        } else if group == Group::Function && previous == Tail::Constructor {
            self.scopes[self.current].constructor = true;
        } else if group == Group::FunctionType
            && let Tail::Bare(index) = previous
            && self.names[index as usize].role == Role::Type
        {
            // In T Function<T>(), T belongs to the following signature.
            self.names[index as usize].scope = self.current as u32;
        }
    }

    fn elements(&self) -> Elements {
        match self.contexts.last() {
            Some(Context::Collection(elements)) => *elements,
            _ => Elements::UNKNOWN,
        }
    }

    #[inline(never)]
    fn name(&mut self, span: Span, mut role: Role, mut origin: Origin) {
        let index = self.names.len() as u32;
        let mut link = NO_NAME;
        let mut previous = NO_NAME;
        let tail = std::mem::replace(&mut self.tail, Tail::Other);
        match role {
            Role::Declaration(binding) => {
                (origin, link, previous) = self.bind_declaration(span, binding, tail);
            }
            Role::Value => {
                if span.end - span.start == 1 && self.source.as_bytes()[span.start as usize] == b'_'
                {
                    if self.patterns == 0 {
                        return;
                    }
                    origin = Origin::Wildcard;
                }
                self.tail = Tail::Bare(index);
            }
            Role::ThisMember if tail == Tail::ThisDot && self.scopes[self.current].constructor => {
                role = Role::InitializerField;
            }
            Role::Call | Role::Annotation | Role::ThisMember => self.tail = Tail::Bare(index),
            Role::Label if matches!(self.contexts.last(), Some(Context::Record)) => {
                origin = Origin::RecordLabel;
            }
            Role::Type
            | Role::Property
            | Role::Method
            | Role::ConstructorTarget
            | Role::AnnotationMember => {
                match tail {
                    Tail::ConstructorDot if role == Role::Method => role = Role::ConstructorTarget,
                    Tail::AliasTarget if role == Role::Type => {
                        if let Some(alias) = self
                            .names
                            .get_mut(self.scopes[self.current].declared_type as usize)
                        {
                            alias.link = index;
                        }
                    }
                    Tail::Dot(owner) => {
                        origin = Origin::Qualified;
                        self.names[owner as usize].previous = index;
                        link = owner;
                    }
                    Tail::ShorthandDot(owner) if matches!(role, Role::Method | Role::Property) => {
                        origin = Origin::Shorthand;
                        link = owner;
                    }
                    Tail::ThisDot | Tail::InstanceDot
                        if matches!(role, Role::Method | Role::Property) =>
                    {
                        origin = Origin::Instance;
                    }
                    _ => {}
                }
                if matches!(role, Role::Type | Role::Property) {
                    self.tail = Tail::Bare(index);
                }
            }
            _ => {}
        }
        self.names.push(Name {
            span,
            role,
            origin,
            invoked: matches!(role, Role::Method | Role::Call),
            generic: false,
            scope: self.current as u32,
            link,
            previous,
        });
    }

    #[inline(never)]
    fn bind_declaration(&mut self, span: Span, binding: Binding, tail: Tail) -> (Origin, u32, u32) {
        let text = span_text(self.source, span);
        let mut origin = Origin::Lexical;
        match binding {
            Binding::Variable { .. } | Binding::Parameter if text == "_" => {
                return (Origin::Wildcard, NO_NAME, NO_NAME);
            }
            Binding::Parameter if tail == Tail::ThisDot => origin = Origin::FieldFormal,
            Binding::Extension if tail == Tail::Extension => origin = Origin::Extension,
            // Constructors, operators and labels do not bind ordinary names.
            Binding::ConstructorType | Binding::Constructor => {
                if binding == Binding::Constructor {
                    self.constructors.insert((self.current, text));
                }
                self.tail = Tail::Constructor;
                return (origin, NO_NAME, NO_NAME);
            }
            Binding::Operator | Binding::Label => return (origin, NO_NAME, NO_NAME),
            Binding::EnumMember => self.tail = Tail::Constructor,
            Binding::TypeAlias => self.scopes[self.current].declared_type = self.names.len() as u32,
            _ => {}
        }
        // Signatures introduce a scope for type parameters.
        // The declared function or alias binds in the parent.
        let scope = match binding {
            Binding::Parameter | Binding::SuperParameter | Binding::Field { .. }
                if self.scopes[self.current].group == Some(Group::FunctionFormal) =>
            {
                self.scopes[self.current].parent
            }
            Binding::Function | Binding::Method | Binding::Accessor | Binding::TypeAlias => {
                self.scopes[self.current].parent
            }
            _ => self.current,
        };
        if self.scopes[scope].static_member
            && matches!(
                binding,
                Binding::Field { .. } | Binding::Accessor | Binding::Method
            )
        {
            origin = Origin::Static;
            // A comma can introduce more fields in this declaration.
            self.scopes[scope].static_member = matches!(binding, Binding::Field { .. });
        }
        let link = match binding {
            Binding::Variable { .. } | Binding::Field { .. } => {
                let ty = self.scopes[self.current].declared_type;
                if ty != NO_NAME {
                    self.tail = Tail::Declarator;
                }
                ty
            }
            Binding::Parameter | Binding::SuperParameter => self.scopes[self.current].declared_type,
            _ => NO_NAME,
        };
        (origin, link, self.declare(scope, text, binding))
    }
}
