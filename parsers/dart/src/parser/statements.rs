use super::{Binding, Context, E, Group, Kind, Parser, Role, Sink};

impl<'a, S: Sink + ?Sized> Parser<'a, '_, S> {
    pub(super) fn items(&mut self, context: Context<'a>) {
        while self.pos < self.items.len() {
            // A new class cannot be a statement or a class member. Unwind
            // scopes left open while editing the preceding declaration.
            if context != Context::Unit
                && (matches!(self.current(), Kind::RBrace | Kind::Class)
                    || self.interpolation_end())
            {
                break;
            }
            let start = self.pos;
            if context == Context::Local {
                self.statement();
            } else if !self.declaration(context) {
                self.atom();
            }
            self.eat(Kind::Semicolon);
            self.progress(start);
        }
    }

    pub(super) fn block(&mut self) {
        self.nested(Group::Block, |p| {
            let open = p.pos;
            p.expect(Kind::LBrace);
            p.items(Context::Local);
            p.end_brace(open);
        });
    }

    fn after_labels(&self) -> usize {
        let mut i = self.pos;
        while self.word(i) && self.at(i + 1) == Kind::Colon && self.at(i) != Kind::Default {
            i += 2;
        }
        i
    }

    fn labels(&mut self) {
        let end = self.after_labels();
        while self.pos < end {
            self.declare(Binding::Label);
            self.bump();
        }
    }

    fn statement(&mut self) {
        if self.next() == Kind::Colon {
            self.labels();
        }
        match self.current() {
            Kind::LBrace
                if self
                    .close(self.pos)
                    .is_some_and(|i| self.at(i + 1) == Kind::Eq) =>
            {
                self.pattern(None);
                self.bump();
                self.required_expression();
            }
            Kind::LBrace => self.block(),
            Kind::If => self.conditional(false),
            Kind::For => self.for_loop(false),
            Kind::Await if self.next() == Kind::For => {
                self.bump();
                self.for_loop(false);
            }
            Kind::Switch => self.switch(false),
            Kind::While => self.nested(Group::Loop, |p| {
                p.bump();
                if p.current() == Kind::LParen {
                    p.parenthesized();
                }
                p.body(false);
            }),
            Kind::Catch => self.nested(Group::Condition, |p| {
                p.bump();
                if p.current() == Kind::LParen {
                    p.parameters(super::declarations::Parameters::Ordinary);
                }
                if p.current() == Kind::LBrace {
                    p.block();
                }
            }),
            Kind::On if self.type_end(self.pos + 1) > self.pos + 1 => {
                self.bump();
                self.type_reference();
            }
            Kind::Try | Kind::Finally | Kind::Do | Kind::Else => self.bump(),
            Kind::Break | Kind::Continue => {
                self.bump();
                if self.word(self.pos) {
                    self.name(Role::JumpTarget);
                }
            }
            Kind::Return | Kind::Yield | Kind::Throw | Kind::Rethrow => {
                self.bump();
                self.expression();
            }
            _ => {
                // A simple identifier needs either a name after the type,
                // a type suffix or a parameter list to start a declaration.
                let expression = self.current() == Kind::Identifier
                    && !self.word(self.pos + 1)
                    && !matches!(
                        self.next(),
                        Kind::Lt | Kind::Dot | Kind::Question | Kind::LParen
                    );
                if expression || !self.declaration(Context::Local) {
                    self.expression();
                }
            }
        }
    }

    fn body(&mut self, collection: bool) {
        if collection {
            self.collection_entry();
        } else {
            self.statement();
            self.eat(Kind::Semicolon);
        }
    }

    pub(super) fn conditional(&mut self, collection: bool) {
        self.nested(Group::Condition, |p| {
            p.bump();
            p.expect(Kind::LParen);
            p.expression();
            if p.eat(Kind::Case) {
                p.pattern(None);
                p.guard(Kind::RParen);
            }
            p.expect(Kind::RParen);
            p.body(collection);
            // The pattern bindings are visible only in the then branch.
        });
        if self.eat(Kind::Else) {
            self.nested(Group::Block, |p| p.body(collection));
        }
    }

    pub(super) fn for_loop(&mut self, collection: bool) {
        self.nested(Group::Loop, |p| {
            p.bump();
            let closed = p.current() == Kind::LParen && p.close(p.pos).is_some();
            p.expect(Kind::LParen);
            p.declaration(Context::Local);
            while !matches!(p.current(), Kind::RParen | Kind::RBrace | Kind::Eof)
                && !p.interpolation_end()
            {
                // If the header is unfinished, keep the body in the loop
                // scope and let the following statement resume outside it.
                if !closed
                    && matches!(
                        p.current(),
                        Kind::LBrace | Kind::Final | Kind::Var | Kind::Return
                    )
                {
                    break;
                }
                let start = p.pos;
                p.atom();
                p.progress(start);
            }
            p.expect(Kind::RParen);
            p.body(collection);
        });
    }

    pub(super) fn switch(&mut self, expression: bool) {
        self.nested(Group::Switch, |p| {
            p.bump();
            if p.current() == Kind::LParen {
                p.parenthesized();
            }
            let open = p.pos;
            if !p.eat(Kind::LBrace) {
                p.mark(E::Error);
                return;
            }
            while !matches!(p.current(), Kind::Eof | Kind::RBrace) && !p.interpolation_end() {
                let start = p.pos;
                if !expression {
                    p.labels();
                }
                p.nested(Group::Case, |p| {
                    if !p.eat(Kind::Default) {
                        p.eat(Kind::Case);
                        p.pattern(None);
                        p.guard(if expression { Kind::Arrow } else { Kind::Colon });
                    }
                    if expression {
                        p.expect(Kind::Arrow);
                        p.expression();
                        p.eat(Kind::Comma);
                    } else {
                        p.expect(Kind::Colon);
                        while !matches!(
                            p.current(),
                            Kind::Eof | Kind::Case | Kind::Default | Kind::RBrace
                        ) && !p.interpolation_end()
                        {
                            if matches!(p.at(p.after_labels()), Kind::Case | Kind::Default) {
                                break;
                            }
                            let start = p.pos;
                            p.statement();
                            p.eat(Kind::Semicolon);
                            p.progress(start);
                        }
                    }
                });
                p.progress(start);
            }
            p.end_brace(open);
        });
    }

    fn guard(&mut self, stop: Kind) {
        if !self.eat(Kind::When) {
            return;
        }
        let first = self.pos;
        while !matches!(
            self.current(),
            Kind::Eof | Kind::Semicolon | Kind::RBrace | Kind::RParen | Kind::Arrow
        ) && self.current() != stop
        {
            let start = self.pos;
            // In a switch expression the arrow after a parenthesized
            // guard belongs to the arm, even for the empty record ().
            if stop == Kind::Arrow && self.current() == Kind::LParen {
                self.parenthesized();
            } else {
                self.atom_at(start == first);
            }
            self.progress(start);
        }
    }

    // Both a named type and a record type can introduce a variable.
    // A typed wildcard consumes the type but introduces no binding.
    fn typed_pattern(&mut self, end: usize, binding: Option<bool>) -> bool {
        if end == self.pos || !self.identifier(end) || matches!(self.at(end), Kind::When | Kind::As)
        {
            return false;
        }
        self.type_until(end);
        if !self.eat(Kind::Underscore) {
            self.declare(Binding::Variable {
                readonly: binding.unwrap_or(false),
            });
        }
        true
    }

    // A relational or constant operand is an expression, even inside a
    // var or final destructuring pattern. Leave delimiters to the caller.
    fn pattern_operand(&mut self) {
        let constant = self.current() == Kind::Const;
        self.bump();
        match self.current() {
            Kind::LParen if constant => self.parenthesized(),
            Kind::Eof
            | Kind::Comma
            | Kind::Colon
            | Kind::RParen
            | Kind::RBrace
            | Kind::RBracket
            | Kind::Arrow
            | Kind::Semicolon
            | Kind::InterpolationEnd => return,
            _ => self.atom_at(true),
        }
        while self.current() == Kind::Dot {
            self.atom();
        }
    }

    pub(super) fn pattern(&mut self, inherited: Option<bool>) {
        let map = self.pos > 0 && self.at(self.pos - 1) == Kind::LBrace;
        self.nested(Group::Pattern, |p| {
            let mut binding = inherited;
            while !matches!(
                p.current(),
                Kind::Eof
                    | Kind::Semicolon
                    | Kind::RParen
                    | Kind::RBrace
                    | Kind::RBracket
                    | Kind::When
                    | Kind::Arrow
                    | Kind::Eq
                    | Kind::In
            ) && !p.interpolation_end()
            {
                match p.current() {
                    Kind::Lt if p.starts_collection() => {
                        p.angles(false);
                    }
                    Kind::As if p.type_end(p.pos + 1) > p.pos + 1 => {
                        p.take(E::Keyword);
                        p.type_reference();
                    }
                    Kind::Var | Kind::Final => {
                        binding = Some(p.current() == Kind::Final);
                        p.bump();
                    }
                    Kind::EqEq | Kind::NotEq | Kind::Const | Kind::Lt | Kind::Gt => {
                        p.pattern_operand();
                        binding = inherited;
                    }
                    Kind::OtherOperator if p.spelling() == "<=" => {
                        p.pattern_operand();
                        binding = inherited;
                    }
                    Kind::LParen
                        if map && p.close(p.pos).is_some_and(|i| p.at(i + 1) == Kind::Colon) =>
                    {
                        p.parenthesized();
                    }
                    Kind::LParen | Kind::LBracket | Kind::LBrace => {
                        if p.current() == Kind::LParen
                            && p.typed_pattern(p.type_end(p.pos), binding)
                        {
                            binding = inherited;
                            continue;
                        }
                        let close = match p.current() {
                            Kind::LParen => Kind::RParen,
                            Kind::LBracket => Kind::RBracket,
                            _ => Kind::RBrace,
                        };
                        p.bump();
                        p.pattern(binding);
                        p.expect(close);
                        binding = inherited;
                    }
                    Kind::Comma | Kind::Or | Kind::And => {
                        binding = inherited;
                        p.bump();
                    }
                    Kind::Colon
                        if map
                            || p.pos > 0
                                && matches!(
                                    p.at(p.pos - 1),
                                    Kind::LParen | Kind::Comma | Kind::LBrace
                                ) =>
                    {
                        p.bump()
                    }
                    Kind::Colon => break,
                    Kind::Underscore if !matches!(p.next(), Kind::Lt | Kind::LParen) => p.bump(),
                    Kind::Null | Kind::True | Kind::False => p.bump(),
                    _ if p.word(p.pos)
                        && p.next() == Kind::Colon
                        && p.pos > 0
                        && matches!(p.at(p.pos - 1), Kind::LParen | Kind::Comma | Kind::LBrace) =>
                    {
                        p.name(if map { Role::Value } else { Role::PatternField });
                        p.bump();
                    }
                    _ if p.word(p.pos) => {
                        let end = p.type_end(p.pos);
                        if p.typed_pattern(end, binding) {
                            binding = inherited;
                        } else if p.at(end) == Kind::LParen {
                            p.type_until(end);
                        } else if let Some(readonly) = binding {
                            p.declare(Binding::Variable { readonly });
                            binding = inherited;
                        } else {
                            p.name(Role::Value);
                        }
                    }
                    _ => p.bump(),
                }
            }
        });
    }
}
