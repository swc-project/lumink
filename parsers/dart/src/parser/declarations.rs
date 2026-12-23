// Portions copyright (c) 2012, the Dart project authors. All rights reserved.
// Adapted under the BSD-style license in licenses/LICENSE-DART-BSD-3-Clause.txt.
// See THIRD_PARTY_NOTICES.md for attribution and adaptations.

use super::{Binding, Context, E, Group, Kind, Parser, Role, Sink};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Parameters {
    Ordinary,
    Catch,
    Primary,
    Representation,
}

impl<'a, S: Sink + ?Sized> Parser<'a, '_, S> {
    pub(super) fn annotations(&mut self) {
        while self.eat(Kind::At) {
            self.name(Role::Annotation);
            while self.eat(Kind::Dot) {
                self.name(Role::AnnotationMember);
            }
            let generic = self.expression_angles(self.pos).is_some();
            if generic {
                self.angles(false);
                if self.eat(Kind::Dot) {
                    self.name(Role::AnnotationMember);
                }
            }
            // parseArgumentsOptMetadata: a separated parenthesis can
            // start the return type of the following declaration.
            if self.current() == Kind::LParen
                && (generic
                    || self.items[self.pos - 1].span(self.overflow).end
                        == self.items[self.pos].start
                    || self
                        .close(self.pos)
                        .is_some_and(|end| matches!(self.at(end + 1), Kind::Class | Kind::Enum)))
            {
                self.arguments();
            }
        }
    }

    pub(super) fn declaration(&mut self, context: Context<'a>) -> bool {
        if self.current() == Kind::At {
            self.annotations();
        }
        if context == Context::Unit {
            if matches!(
                self.current(),
                Kind::Import | Kind::Export | Kind::Part | Kind::Library
            ) {
                self.nested(Group::Directive, Self::directive);
                return true;
            }
            while matches!(
                self.current(),
                Kind::Sealed
                    | Kind::Abstract
                    | Kind::Interface
                    | Kind::Base
                    | Kind::Final
                    | Kind::Mixin
            ) && (self.next() == Kind::Class
                || self.current() != Kind::Mixin
                    && matches!(
                        self.next(),
                        Kind::Mixin | Kind::Interface | Kind::Base | Kind::Final
                    ))
            {
                self.bump();
            }
            match self.current() {
                Kind::Class | Kind::Mixin | Kind::Enum | Kind::Extension => {
                    self.type_declaration();
                    return true;
                }
                Kind::Typedef if self.next() != Kind::LParen || self.before_record_type() => {
                    self.alias();
                    return true;
                }
                _ => {}
            }
        }

        let member = matches!(context, Context::Member(_));
        if member
            && self.current() == Kind::This
            && matches!(self.next(), Kind::Colon | Kind::LBrace | Kind::Semicolon)
        {
            self.bump();
            self.nested(Group::PrimaryBody, |p| p.function_tail(true));
            return true;
        }
        let mut readonly = false;
        let mut variable = false;
        while self.word(self.pos) {
            match self.current() {
                Kind::Const if context == Context::Local && self.const_expression() => {
                    return false;
                }
                Kind::Const | Kind::Final => {
                    readonly = true;
                    variable = true;
                }
                Kind::Var => variable = true,
                Kind::Late | Kind::External
                    if self.word(self.pos + 1) || self.before_record_type() => {}
                Kind::Static | Kind::Covariant | Kind::Abstract
                    if member && (self.next() != Kind::LParen || self.before_record_type()) => {}
                _ => break,
            }
            self.bump();
        }
        if let Context::Member(owner) = context
            && (self.eat(Kind::New)
                || self.eat(Kind::Factory)
                || (matches!(self.next(), Kind::LParen | Kind::Dot) && self.spelling() == owner))
        {
            // A concise constructor can omit the owner and the name.
            if self.word(self.pos) {
                self.declare(if self.spelling() == owner {
                    Binding::ConstructorType
                } else {
                    Binding::Constructor
                });
                if self.eat(Kind::Dot) {
                    self.declare(Binding::Constructor);
                }
            }
            self.function(true);
            return true;
        }

        if context == Context::Local && self.current() == Kind::LParen && self.has_body(self.pos) {
            return false;
        }
        let end = self.declaration_type_end(self.pos);
        let record_type =
            self.current() == Kind::LParen && self.word(end) && self.at(end) != Kind::In;
        // skipOuterPattern also accepts type arguments before a list or map.
        if variable
            && !member
            && (self.starts_collection()
                || (self.current() == Kind::LParen && !record_type)
                || (self.word(self.pos) && self.at(end) == Kind::LParen))
        {
            self.pattern(Some(readonly));
            if self.eat(Kind::Eq) {
                self.required_expression();
            }
            return true;
        }
        let typed = self.typed_declaration(context, end);
        let name = if typed { end } else { self.pos };
        let params = if self.at(name + 1) != Kind::Lt || self.at(name + 2) == Kind::LParen {
            // A method cannot declare a record type as its type parameter.
            // In operator <(...) the '<' is the name.
            name + 1
        } else {
            self.after_angles(name + 1)
        };
        let accessor = matches!(self.at(name), Kind::Get | Kind::Set) && self.word(name + 1);
        // parseOperatorName: "operator<T>(...)" declares an ordinary method.
        let operator = member
            && self.at(name) == Kind::Operator
            && params == name + 1
            && matches!(
                self.at(params),
                Kind::LBracket
                    | Kind::OtherOperator
                    | Kind::Star
                    | Kind::Lt
                    | Kind::Gt
                    | Kind::EqEq
            );
        let function = self.identifier(name)
            && self.at(params) == Kind::LParen
            && (context != Context::Local || typed || self.has_body(params));
        if function || accessor || operator {
            // The signature belongs to the function scope, including a
            // return type referring to a later type parameter.
            self.nested(Group::Function, |p| {
                if typed {
                    p.type_until(end);
                }
                if accessor || operator {
                    p.take(E::Keyword);
                }
                if operator {
                    p.operator_name();
                } else if accessor {
                    p.declare(Binding::Accessor);
                } else if member {
                    p.declare(Binding::Method);
                } else {
                    p.declare(Binding::Function);
                }
                p.function_tail(false);
            });
            return true;
        }
        if !typed && !variable {
            return false;
        }
        let binding = if member {
            Binding::Field { readonly }
        } else {
            Binding::Variable { readonly }
        };
        self.with_declared_type(name, |p| {
            if typed {
                p.type_until(end);
            }
            if !p.word(p.pos) {
                p.mark(E::Error);
                return;
            }
            loop {
                p.declare(binding);
                if p.eat(Kind::Eq) {
                    p.required_expression();
                }
                if !p.eat(Kind::Comma) || !p.word(p.pos) {
                    break;
                }
            }
        });
        true
    }

    fn nominal_type(&self, end: usize) -> bool {
        if end <= self.pos || !self.identifier(self.pos) {
            return false;
        }
        let after = self.after_angles(self.pos + 1);
        end == after || (end == after + 1 && self.at(after) == Kind::Question)
    }

    // The first name in this region supplies the type for all declarators.
    // A function's return type or a record field cannot do so. This pair
    // of markers adds no recursion and is skipped by syntax-only sinks.
    #[inline]
    fn with_declared_type(&mut self, end: usize, body: impl FnOnce(&mut Self)) {
        let nominal = self.sink.wants_markers() && self.nominal_type(end);
        if nominal {
            self.mark(E::Begin(Group::TypedDeclaration));
        }
        body(self);
        if nominal {
            self.mark(E::End(Group::TypedDeclaration));
        }
    }

    fn typed_declaration(&self, context: Context<'_>, end: usize) -> bool {
        if end <= self.pos || !self.identifier(end) {
            return false;
        }
        if context == Context::Local {
            if self.at(end - 1) == Kind::Question && self.conditional_tail(end) {
                return false;
            }
            if self.at(end) == Kind::As && self.type_end(end + 1) > end + 1 {
                return false;
            }
        }
        match self.current() {
            Kind::Await => self.next() == Kind::Dot,
            Kind::Get | Kind::Set => false,
            _ => true,
        }
    }

    fn before_record_type(&self) -> bool {
        let start = self.pos + 1;
        self.at(start) == Kind::LParen
            && !self.has_body(start)
            && self.identifier(self.type_end(start))
    }

    fn const_expression(&self) -> bool {
        let start = self.pos + 1;
        let end = self.type_end(start);
        if self.at(start) == Kind::LParen {
            return !self.identifier(end);
        }
        !self.word(start) || matches!(self.at(end), Kind::LParen | Kind::Dot)
    }

    // In 'test ? x = value : other', the colon settles the ambiguity
    // with a nullable declaration. Skip nested groups, including map keys.
    fn conditional_tail(&self, name: usize) -> bool {
        let mut i = self.after_angles(name + 1);
        if self.at(i) == Kind::LParen {
            return self
                .close(i)
                .is_some_and(|end| self.at(end + 1) == Kind::Colon);
        }
        if self.at(i) != Kind::Eq {
            return self.at(i) == Kind::Colon;
        }
        let mut pending = 0;
        loop {
            i += 1;
            match self.at(i) {
                Kind::Colon if pending == 0 => return true,
                Kind::Colon => pending -= 1,
                Kind::Question => pending += 1,
                Kind::Eof
                | Kind::Comma
                | Kind::Semicolon
                | Kind::RParen
                | Kind::RBrace
                | Kind::RBracket => return false,
                _ => i = self.close(i).unwrap_or(i),
            }
        }
    }

    fn operator_name(&mut self) {
        let kind = E::Name(Role::Declaration(Binding::Operator));
        match self.current() {
            Kind::Gt => self.shift(kind),
            Kind::LBracket => {
                // The scanner keeps brackets separate for list literals.
                // Never swallow trivia while joining an operator declaration.
                let mut span = self.current_span();
                self.pos += 1;
                if self.current() != Kind::RBracket || self.items[self.pos].start != span.end {
                    self.emit(E::Error, span);
                    return;
                }
                span.end = self.current_span().end;
                self.pos += 1;
                if self.current() == Kind::Eq && self.items[self.pos].start == span.end {
                    span.end = self.current_span().end;
                    self.pos += 1;
                }
                self.emit(kind, span);
            }
            _ => self.take(kind),
        }
    }

    fn directive(&mut self) {
        self.bump();
        while !matches!(self.current(), Kind::Eof | Kind::Semicolon | Kind::RBrace) {
            if self.eat(Kind::As) {
                self.declare(Binding::Import);
            } else {
                self.bump();
            }
        }
    }

    fn alias(&mut self) {
        self.bump();
        self.nested(Group::Alias, |p| {
            // A legacy function typedef can put a return type before
            // its name, including a nullable record.
            let end = p.type_end(p.pos);
            if end > p.pos && p.word(end) {
                p.type_until(end);
            }
            p.declare(Binding::TypeAlias);
            p.type_parameters();
            if p.eat(Kind::Eq) {
                p.type_reference();
            } else if p.current() == Kind::LParen {
                p.parameters(Parameters::Ordinary);
            }
        });
    }

    fn type_declaration(&mut self) {
        let binding = match self.current() {
            Kind::Mixin => Binding::Mixin,
            Kind::Enum => Binding::Enum,
            Kind::Extension => Binding::Extension,
            _ => Binding::Class,
        };
        self.bump();
        let representation = binding == Binding::Extension && self.current() == Kind::Type;
        if representation {
            self.take(E::Keyword);
        }
        self.eat(Kind::Const);
        let owner = self.spelling();
        let unnamed =
            binding == Binding::Extension && !representation && self.current() == Kind::On;
        if !unnamed && self.word(self.pos) && !self.starts_void_function() {
            self.declare(binding);
        }
        self.nested(Group::TypeBody(binding), |p| {
            p.type_parameters();
            if p.eat(Kind::Dot) {
                p.declare(Binding::Constructor);
            }
            if p.current() == Kind::LParen {
                p.parameters(if representation {
                    Parameters::Representation
                } else {
                    Parameters::Primary
                });
            }
            while matches!(
                p.current(),
                Kind::Extends | Kind::Implements | Kind::With | Kind::On | Kind::Eq | Kind::Comma
            ) {
                let superclass = binding == Binding::Class && p.current() == Kind::Extends;
                p.bump();
                let end = p.type_end(p.pos);
                if end == p.pos {
                    p.mark(E::Error);
                    continue;
                }
                if superclass && p.nominal_type(end) {
                    p.name(Role::Superclass);
                }
                p.type_until(end);
            }
            if p.word(p.pos) && p.spelling() == "native" && p.next() == Kind::String {
                p.take(E::Keyword);
                p.bump();
            }
            if !p.eat(Kind::LBrace) {
                return;
            }
            if binding == Binding::Enum {
                p.enum_values();
            }
            p.items(Context::Member(owner));
            p.expect(Kind::RBrace);
        });
    }

    fn enum_values(&mut self) {
        while !matches!(self.current(), Kind::Semicolon | Kind::RBrace | Kind::Eof) {
            self.annotations();
            self.declare(Binding::EnumMember);
            if self.expression_angles(self.pos).is_some() {
                self.angles(false);
            }
            if self.eat(Kind::Dot) {
                self.name(Role::Method);
            }
            if self.current() == Kind::LParen {
                self.arguments();
            }
            if !self.eat(Kind::Comma) {
                break;
            }
        }
        self.eat(Kind::Semicolon);
    }

    pub(super) fn has_body(&self, params: usize) -> bool {
        self.close(params)
            .is_some_and(|end| self.body_start(end + 1))
    }

    pub(super) fn body_start(&self, mut i: usize) -> bool {
        if matches!(self.at(i), Kind::Async | Kind::Sync) {
            i += 1;
            i += usize::from(self.at(i) == Kind::Star);
        }
        matches!(self.at(i), Kind::LBrace | Kind::Arrow)
    }

    pub(super) fn function(&mut self, constructor: bool) {
        self.nested(Group::Function, |p| p.function_tail(constructor));
    }

    fn function_tail(&mut self, constructor: bool) {
        self.type_parameters();
        if self.current() == Kind::LParen {
            self.parameters(Parameters::Ordinary);
        }
        if self.eat(Kind::Async) || self.eat(Kind::Sync) {
            self.eat(Kind::Star);
        }
        if constructor && self.eat(Kind::Colon) {
            // A redirect is the sole initializer. A call inside an assignment
            // or an argument is an ordinary member access, even on `this`.
            if self.current() == Kind::This
                && self.next() == Kind::Dot
                && self.word(self.pos + 2)
                && self.at(self.pos + 3) == Kind::LParen
            {
                self.bump();
                self.bump();
                self.name(Role::ConstructorTarget);
                self.arguments();
            }
            let mut at_initializer_start = true;
            while !matches!(self.current(), Kind::Semicolon | Kind::RBrace | Kind::Eof) {
                // The first brace can also be an initializer expression.
                if self.current() == Kind::LBrace
                    && !matches!(
                        self.at(self.pos - 1),
                        Kind::Eq | Kind::Gt | Kind::Const | Kind::Colon
                    )
                    && !(self.at(self.pos - 1) == Kind::Question
                        && self
                            .close(self.pos)
                            .is_some_and(|end| self.at(end + 1) == Kind::Colon))
                {
                    break;
                }
                let start = self.pos;
                let field =
                    at_initializer_start && self.next() == Kind::Eq && self.identifier(start);
                at_initializer_start = self.current() == Kind::Comma;
                // A brace following the initializer's outer parentheses
                // starts the constructor body. Closures inside still parse.
                if field {
                    self.name(Role::InitializerField);
                } else if self.current() == Kind::LParen
                    && self
                        .close(start)
                        .is_some_and(|i| self.at(i + 1) == Kind::LBrace)
                {
                    self.parenthesized();
                } else {
                    self.atom();
                }
                self.progress(start);
            }
        }
        if constructor && self.eat(Kind::Eq) {
            self.factory_target();
        } else if self.eat(Kind::Arrow) {
            self.required_expression();
        } else if self.current() == Kind::LBrace {
            self.block();
        }
    }

    fn factory_target(&mut self) {
        if !self.identifier(self.pos) {
            // Keep highlighting malformed initializers such as `new() = 42`.
            self.required_expression();
            return;
        }
        self.atom_at(true);
        // In p.C<T>.named and p.C.named the middle name is a type.
        // A single dot is ambiguous until we know if p is an import prefix.
        if self.current() == Kind::Dot
            && self.word(self.pos + 1)
            && matches!(self.at(self.pos + 2), Kind::Dot | Kind::Lt)
        {
            self.bump();
            self.name(Role::Type);
            if self.current() == Kind::Lt {
                self.angles(false);
            }
        }
        if self.eat(Kind::Dot) {
            self.name(Role::ConstructorTarget);
        }
    }

    fn formal(&mut self, binding: Binding) {
        let end = self.declaration_type_end(self.pos);
        let start = if self.word(end) { end } else { self.pos };
        let qualified =
            matches!(self.at(start), Kind::This | Kind::Super) && self.at(start + 1) == Kind::Dot;
        let binding = if qualified && binding == Binding::Parameter && self.at(start) == Kind::Super
        {
            Binding::SuperParameter
        } else {
            binding
        };
        let name = if qualified { start + 2 } else { start };
        let header = |p: &mut Self| {
            p.type_until(start);
            if qualified {
                p.bump();
                p.bump();
            }
            p.declare(binding);
        };
        if self.word(name) && self.at(self.after_angles(name + 1)) == Kind::LParen {
            // The return type can refer to a later type parameter. Only
            // the callback name itself is visible in the enclosing body.
            self.nested(Group::FunctionFormal, |p| {
                header(p);
                p.type_parameters();
                p.nested(Group::FunctionType, |p| p.parameters(Parameters::Ordinary));
                p.eat(Kind::Question);
            });
        } else if qualified {
            header(self);
        } else {
            self.with_declared_type(start, header);
        }
    }

    pub(super) fn parameters(&mut self, kind: Parameters) {
        self.nested(Group::Parameters, |p| {
            let closed = p.close(p.pos).is_some();
            p.expect(Kind::LParen);
            let mut optional = None;
            while !matches!(
                p.current(),
                Kind::Eof | Kind::RParen | Kind::Semicolon | Kind::Arrow | Kind::RBrace
            ) && !p.interpolation_end()
            {
                if optional.is_none() && matches!(p.current(), Kind::LBrace | Kind::LBracket) {
                    optional = Some(if p.current() == Kind::LBrace {
                        Kind::RBrace
                    } else {
                        Kind::RBracket
                    });
                    p.bump();
                    continue;
                }
                // An incomplete parameter list cannot contain a function
                // body. Leave the next declaration and its scope intact.
                if !closed && p.starts_void_function() && p.has_body(p.after_angles(p.pos + 2)) {
                    break;
                }
                let start = p.pos;
                p.annotations();
                let mut binding = match kind {
                    Parameters::Catch => Binding::Variable { readonly: false },
                    Parameters::Representation => Binding::Field { readonly: true },
                    Parameters::Ordinary | Parameters::Primary => Binding::Parameter,
                };
                while matches!(
                    p.current(),
                    Kind::Required | Kind::Covariant | Kind::Final | Kind::Var
                ) && (p.word(p.pos + 1)
                    || (p.next() == Kind::LParen && p.word(p.type_end(p.pos + 1))))
                {
                    if kind == Parameters::Primary && matches!(p.current(), Kind::Var | Kind::Final)
                    {
                        binding = Binding::Field {
                            readonly: p.current() == Kind::Final,
                        };
                    }
                    p.take(E::Keyword);
                }
                p.formal(binding);
                if p.eat(Kind::Eq) || p.eat(Kind::Colon) {
                    p.required_expression();
                }
                p.progress(start);
                if !p.eat(Kind::Comma) {
                    break;
                }
                if optional == Some(Kind::RBracket) && p.current() == Kind::RBracket {
                    break;
                }
            }
            if let Some(end) = optional {
                p.expect(end);
            }
            p.expect(Kind::RParen);
        });
    }
}
