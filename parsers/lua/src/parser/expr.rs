use super::*;

// Zero stops every subexpression. Unary operators bind at level 12.
const PRECEDENCE: [u8; T::Eof as usize + 1] = {
    let mut table = [0; T::Eof as usize + 1];
    macro_rules! binary {
        ($level:literal, $($op:ident),+) => {
            $(table[T::$op as usize] = $level;)+
        };
    }
    binary!(1, Or, LogicalOr, Coalesce);
    binary!(2, And, LogicalAnd);
    binary!(3, Lt, Le, Gt, Ge, Eq, Ne, NotEqual);
    binary!(4, BitOr);
    binary!(5, BitXor);
    binary!(6, BitAnd);
    binary!(7, Shl, Shr, ArithmeticShr);
    binary!(9, Concat);
    binary!(10, Plus, Minus);
    binary!(11, Mul, Div, IDiv, Mod);
    binary!(14, Pow);
    table
};

fn arguments(kind: T) -> bool {
    matches!(
        kind,
        T::LeftParen | T::String | T::LongString | T::LeftBrace
    )
}

impl<const REDUCTIONS: bool> Parser<'_, REDUCTIONS> {
    pub(super) fn list(&mut self) -> u32 {
        let mut count = 0;
        loop {
            self.expr();
            count += 1;
            if !self.eat(T::Comma) {
                return count;
            }
        }
    }

    pub(super) fn expr(&mut self) {
        self.subexpr(0, false);
    }

    // Only a colon at the current level of a ternary's middle operand
    // separates branches. Nested argument lists, indices and groups reset it.
    pub(super) fn subexpr(&mut self, limit: u8, in_middle: bool) {
        if !self.enter() {
            self.reduce_here(R::Atom(T::Invalid));
            return;
        }
        let first = self.current;
        match first.kind {
            T::Minus | T::Len | T::Not | T::Bang | T::BitXor => {
                self.bump();
                self.subexpr(12, in_middle);
                self.reduce(R::Unary(first.kind), first.span);
            }
            T::Name if self.lexer.version == LuaVersion::LuaJit && self.peek() == T::Arrow => {
                self.short_function(in_middle);
            }
            T::LogicalOr | T::BitOr if self.lexer.version == LuaVersion::LuaJit => {
                self.short_function(in_middle);
            }
            T::Name | T::LeftParen => {
                self.prefix(in_middle);
            }
            T::LeftBrace => self.table(),
            T::Function => self.function(Function::Anonymous),
            T::Number | T::String | T::LongString | T::Nil | T::True | T::False | T::Dots => {
                self.literal()
            }
            _ => {
                self.here(E::Error(Error::MissingExpression));
                self.reduce_here(R::Atom(T::Invalid));
                self.depth -= 1;
                return;
            }
        }
        loop {
            let level = PRECEDENCE[self.current.kind as usize];
            if level <= limit {
                break;
            }
            let op = self.current;
            self.bump();
            self.subexpr(level, in_middle);
            if matches!(op.kind, T::Concat | T::Pow) && self.at(op.kind) {
                self.right_chain(op.kind, level, in_middle);
            }
            self.reduce(R::Binary(op.kind), op.span);
        }
        if limit == 0 && self.at(T::Question) {
            let question = self.bump();
            self.subexpr(0, true);
            if self.at(T::Colon) {
                self.current.kind = T::ConditionalColon;
                self.bump();
            } else {
                self.here(E::Error(Error::Missing(T::Colon)));
            }
            self.subexpr(0, in_middle);
            self.reduce(R::Conditional, question);
        }
        self.depth -= 1;
    }

    // Each right-associative operator has its own precedence level. Consume
    // equal-precedence operands in source order without increasing depth.
    // Only a consumer of reductions needs the pending operator positions.
    fn right_chain(&mut self, kind: T, level: u8, in_middle: bool) {
        let mut pending = Vec::new();
        while self.at(kind) {
            let span = self.bump();
            if REDUCTIONS {
                pending.push(span);
            }
            self.subexpr(level, in_middle);
        }
        for span in pending.into_iter().rev() {
            self.reduce(R::Binary(kind), span);
        }
    }

    fn literal(&mut self) {
        let token = self.current;
        self.bump();
        self.reduce(R::Atom(token.kind), token.span);
    }

    // The next token determines this name's final role. Even a safe
    // call needs only one significant lookahead after consuming the name.
    #[inline(always)]
    fn bump_name(&mut self, value: Role, callee: Role) -> Span {
        let index = self.output.events.len();
        let name = self.bump_as(value);
        let following = if self.at(T::Safe) {
            self.peek()
        } else {
            self.current.kind
        };
        if arguments(following) {
            self.output.events[index].kind = E::Token(T::Name, callee);
        }
        name
    }

    /// Return whether the final suffix was a call. Neither the prefix nor
    /// earlier calls in the same chain decide the statement kind.
    pub(super) fn prefix(&mut self, in_middle: bool) -> bool {
        let start = self.current.span.start;
        if self.at(T::Name) {
            let name = self.bump_name(Role::Variable, Role::Callee);
            self.reduce(R::Atom(T::Name), name);
        } else {
            self.expect(T::LeftParen);
            self.expr();
            self.expect(T::RightParen);
            self.finish(R::Paren, start);
        }
        let mut call = false;
        loop {
            match self.current.kind {
                T::Colon if in_middle => break,
                T::Dot | T::Colon | T::Safe => {
                    let op = self.current.kind;
                    self.bump();
                    if op == T::Safe && (self.at(T::LeftBracket) || arguments(self.current.kind)) {
                        continue;
                    }
                    let method = op == T::Colon || (op == T::Safe && self.eat(T::Colon));
                    if !self.at(T::Name) {
                        self.here(E::Error(Error::Missing(T::Name)));
                        return false;
                    }
                    if method {
                        self.bump_as(Role::Method);
                    } else {
                        self.bump_name(Role::Field, Role::FieldCallee);
                    }
                    call = false;
                }
                T::LeftBracket => {
                    let open = self.bump();
                    self.expr();
                    self.expect(T::RightBracket);
                    self.finish(R::Index, open.start);
                    call = false;
                }
                kind if arguments(kind) => {
                    let count = self.arguments();
                    self.finish(R::Call(count), start);
                    call = true;
                }
                _ => break,
            }
        }
        call
    }

    fn arguments(&mut self) -> u32 {
        match self.current.kind {
            T::LeftParen => {
                self.bump();
                let count = if self.at(T::RightParen) {
                    0
                } else {
                    self.list()
                };
                self.expect(T::RightParen);
                count
            }
            T::LeftBrace => {
                self.table();
                1
            }
            _ => {
                self.literal();
                1
            }
        }
    }

    pub(super) fn initializer(&mut self, start: u32) {
        if REDUCTIONS && self.at(T::Function) {
            self.reduce(
                R::FunctionInitializer,
                (start..self.current.span.start).into(),
            );
        }
    }

    fn table(&mut self) {
        let open = self.bump_as(Role::Constructor);
        self.reduce(R::TableStart, open);
        while !matches!(self.current.kind, T::RightBrace | T::Eof) {
            let start = self.current.span.start;
            let field = if self.eat(T::LeftBracket) {
                self.expr();
                self.expect(T::RightBracket);
                self.expect(T::Assign);
                Field::Computed
            } else if self.at(T::Name) && self.peek() == T::Assign {
                self.bump_as(Role::TableKey);
                self.bump();
                Field::Named
            } else {
                Field::Array
            };
            self.initializer(start);
            self.expr();
            self.finish(R::TableField(field), start);
            if !self.eat(T::Comma) && !self.eat(T::Semicolon) {
                break;
            }
        }
        self.expect_as(T::RightBrace, Role::Constructor);
        self.finish(R::TableEnd, open.start);
    }
}
