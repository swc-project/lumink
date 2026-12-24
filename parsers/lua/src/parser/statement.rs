use super::*;

fn boundary(kind: T) -> bool {
    matches!(kind, T::End | T::Else | T::ElseIf | T::Until | T::Eof)
}

impl<const REDUCTIONS: bool> Parser<'_, REDUCTIONS> {
    pub(super) fn statement(&mut self) {
        let start = self.current.span.start;
        if self.at(T::Name) {
            self.contextual_keyword();
        }
        let kind = self.current.kind;
        match kind {
            T::Local | T::Const if self.peek() == T::Function => self.function(Function::Local),
            T::Global if self.peek() == T::Function => self.function(Function::Global),
            T::Local | T::Const | T::Global => self.declaration(),
            T::Function => self.function(Function::Named),
            T::For => self.for_loop(),
            T::Repeat => {
                self.bump();
                self.reduce_here(R::ScopeStart);
                self.statements();
                if self.eat(T::Until) {
                    self.condition();
                } else {
                    self.here(E::Error(Error::Missing(T::Until)));
                }
                self.reduce_here(R::ScopeEnd);
            }
            T::If => {
                self.bump();
                self.condition();
                self.expect(T::Then);
                self.block();
                while self.eat(T::ElseIf) {
                    self.condition();
                    self.expect(T::Then);
                    self.block();
                }
                if self.eat(T::Else) {
                    self.block();
                }
                self.expect(T::End);
            }
            T::While | T::Do => {
                if self.eat(T::While) {
                    self.condition();
                }
                self.expect(T::Do);
                self.block();
                self.expect(T::End);
            }
            T::Return => {
                let mark = self.checkpoint();
                self.bump();
                let values = if boundary(self.current.kind) || self.at(T::Semicolon) {
                    0
                } else {
                    self.list()
                };
                self.finish(R::Return(values), start);
                self.recover(mark);
            }
            T::DbColon => {
                self.here(E::RegionStart(Region::Label));
                self.bump_as(Role::Label);
                self.expect_as(T::Name, Role::Label);
                self.expect_as(T::DbColon, Role::Label);
                self.complete(E::RegionEnd(Region::Label), start);
            }
            T::Goto => {
                self.bump_as(Role::Goto);
                self.expect_as(T::Name, Role::Goto);
            }
            T::Name | T::LeftParen => {
                let mark = self.checkpoint();
                self.assignment_or_call();
                self.recover(mark);
            }
            T::Continue | T::Break | T::Semicolon | T::Shebang => {
                self.bump();
            }
            _ => self.unexpected(),
        }
        debug_assert!(self.current.span.start > start || self.at(T::Eof));
    }

    fn contextual_keyword(&mut self) {
        // A call or an assignment to a variable with this spelling stays Lua.
        let text = span_text(self.lexer.source, self.current.span);
        self.current.kind = match (self.lexer.version, text) {
            (LuaVersion::Lua55, "global")
                if matches!(self.peek(), T::Name | T::Function | T::Lt | T::Mul) =>
            {
                T::Global
            }
            (LuaVersion::LuaJit, "const") if matches!(self.peek(), T::Name | T::Function) => {
                T::Const
            }
            (LuaVersion::LuaJit, "continue")
                if boundary(self.peek()) || self.peek() == T::Semicolon =>
            {
                T::Continue
            }
            _ => T::Name,
        };
    }

    fn assignment_or_call(&mut self) {
        let start = self.current.span.start;
        if self.prefix(false) {
            self.finish(R::CallStatement, start);
            return;
        }
        // "~=" denotes XOR assignment only at this statement boundary.
        if self.at(T::CompoundAssign)
            || (self.at(T::Ne) && self.lexer.version == LuaVersion::LuaJit)
        {
            self.current.kind = T::CompoundAssign;
            self.bump();
            self.expr();
            self.finish(R::CompoundAssignment, start);
            return;
        }
        let mut targets = 1;
        while self.eat(T::Comma) {
            if !matches!(self.current.kind, T::Name | T::LeftParen) {
                self.here(E::Error(Error::MissingExpression));
                break;
            }
            self.prefix(false);
            targets += 1;
        }
        let values = if self.eat(T::Assign) {
            self.initializer(start);
            self.list()
        } else {
            self.here(E::Error(Error::Missing(T::Assign)));
            0
        };
        self.finish(R::Assignment { targets, values }, start);
    }

    fn condition(&mut self) {
        let start = self.current.span.start;
        self.expr();
        self.finish(R::Condition, start);
    }

    fn block(&mut self) {
        self.reduce_here(R::ScopeStart);
        self.statements();
        self.reduce_here(R::ScopeEnd);
    }

    fn statements(&mut self) {
        if !self.enter() {
            return;
        }
        // A recovered statement inside a function literal cannot invalidate
        // the surrounding function or a declaration that initializes it.
        let errors = self.errors;
        while !self.unwinding && !boundary(self.current.kind) {
            self.statement();
        }
        self.errors = errors;
        self.depth -= 1;
    }

    fn attribute(&mut self) -> Option<Span> {
        if !self.at(T::Lt) {
            return None;
        }
        self.here(E::RegionStart(Region::Attribute));
        let start = self.bump_as(Role::Attribute).start;
        let name = self.current.span;
        let present = self.expect_as(T::Name, Role::Attribute);
        self.expect_as(T::Gt, Role::Attribute);
        self.complete(E::RegionEnd(Region::Attribute), start);
        present.then_some(name)
    }

    fn bindings(&mut self, role: Role, implicit: Option<Span>) -> u32 {
        let mut count = 0;
        loop {
            if !self.at(T::Name) {
                self.here(E::Error(Error::Missing(T::Name)));
                return count;
            }
            let name = self.bump_as(role);
            let attribute = if role == Role::LoopVariable {
                None
            } else {
                self.attribute().or(implicit)
            };
            self.reduce(R::Binding { attribute }, name);
            count += 1;
            if !self.eat(T::Comma) {
                return count;
            }
        }
    }

    fn declaration(&mut self) {
        let mark = self.checkpoint();
        let global = self.at(T::Global);
        let constant = self.at(T::Const);
        let keyword = self.bump();
        let start = keyword.start;
        let implicit = if self.lexer.version == LuaVersion::Lua55 {
            self.attribute()
        } else {
            constant.then_some(keyword)
        };
        if global && self.eat(T::Mul) {
            if !self.recover(mark) {
                self.finish(
                    R::GlobalDefault {
                        attribute: implicit,
                    },
                    start,
                );
            }
            return;
        }
        let role = if global { Role::Global } else { Role::Local };
        let names = self.bindings(role, implicit);
        let values = if self.eat(T::Assign) {
            self.initializer(start);
            self.list()
        } else {
            0
        };
        if !self.recover(mark) {
            let kind = if global {
                R::Global { names, values }
            } else {
                R::Local { names, values }
            };
            self.finish(kind, start);
        }
    }

    fn for_loop(&mut self) {
        let mark = self.checkpoint();
        let start = self.bump().start;
        let names = self.bindings(Role::LoopVariable, None);
        let generic = !self.eat(T::Assign);
        if generic && !self.expect_as(T::In, Role::Plain) {
            self.recover(mark);
            return;
        }
        let values = self.list();
        let body = self.expect_as(T::Do, Role::Plain);
        if self.recover(mark) {
            if body {
                self.block();
                self.expect(T::End);
            }
            return;
        }
        self.reduce_here(R::ScopeStart);
        self.finish(
            R::For {
                names,
                values,
                generic,
            },
            start,
        );
        self.statements();
        self.reduce_here(R::ScopeEnd);
        self.expect(T::End);
    }

    pub(super) fn function(&mut self, kind: Function) {
        let mark = self.checkpoint();
        let start = self.current.span.start;
        self.here(E::RegionStart(Region::Header));
        if matches!(kind, Function::Local | Function::Global) {
            self.bump();
        }
        self.bump();
        match kind {
            Function::Local => {
                self.expect_as(T::Name, Role::LocalFunction);
            }
            Function::Global => {
                self.expect_as(T::Name, Role::GlobalFunction);
            }
            Function::Named => self.function_name(),
            Function::Anonymous => {}
        }
        self.finish(R::FunctionStart(kind), start);
        let params = self.current.span.start;
        self.parameters(T::LeftParen, T::RightParen);
        self.complete(E::Parameters, params);
        self.complete(E::RegionEnd(Region::Header), start);
        if self.recover(mark) {
            if kind == Function::Anonymous {
                self.reduce_here(R::Atom(T::Invalid));
            }
            return;
        }
        self.block();
        self.expect(T::End);
        self.finish(R::FunctionEnd(kind), start);
    }

    pub(super) fn short_function(&mut self, in_middle: bool) {
        let mark = self.checkpoint();
        let start = self.current.span.start;
        self.here(E::RegionStart(Region::Header));
        self.reduce_here(R::FunctionStart(Function::Anonymous));
        match self.current.kind {
            T::Name => {
                self.bump_as(Role::Parameter);
            }
            T::LogicalOr => {
                self.bump_as(Role::ParameterDelimiter);
            }
            _ => self.parameters(T::BitOr, T::BitOr),
        }
        self.complete(E::Parameters, start);
        self.expect(T::Arrow);
        self.complete(E::RegionEnd(Region::Header), start);
        if self.recover(mark) {
            self.reduce_here(R::Atom(T::Invalid));
            return;
        }
        if self.eat(T::Do) {
            self.block();
            self.expect(T::End);
        } else {
            let body = self.current.span.start;
            self.subexpr(0, in_middle);
            self.finish(R::Return(1), body);
        }
        self.finish(R::FunctionEnd(Function::Anonymous), start);
    }

    fn parameters(&mut self, open: T, close: T) {
        let delimiter = if open == T::BitOr {
            Role::ParameterDelimiter
        } else {
            Role::Plain
        };
        if !self.expect_as(open, delimiter) {
            return;
        }
        while !self.at(close) {
            if self.eat(T::Dots) {
                if self.lexer.version == LuaVersion::Lua55 && self.at(T::Name) {
                    self.bump_as(Role::Parameter);
                }
                // A vararg must come last. Keep any following parameters
                // inside the header even when the declaration is invalid.
                if self.at(T::Comma) {
                    self.unexpected();
                    continue;
                }
                break;
            }
            if !self.expect_as(T::Name, Role::Parameter) {
                break;
            }
            if !self.eat(T::Comma) {
                break;
            }
        }
        self.expect_as(close, delimiter);
    }

    fn function_name(&mut self) {
        if !self.at(T::Name) {
            self.here(E::Error(Error::Missing(T::Name)));
            self.reduce_here(R::Atom(T::Invalid));
            return;
        }
        let role = if matches!(self.peek(), T::Dot | T::Colon) {
            Role::Variable
        } else {
            Role::Function
        };
        let name = self.bump_as(role);
        self.reduce(R::Atom(T::Name), name);
        while self.eat(T::Dot) {
            if !self.at(T::Name) {
                self.here(E::Error(Error::Missing(T::Name)));
                return;
            }
            let role = if matches!(self.peek(), T::Dot | T::Colon) {
                Role::Field
            } else {
                Role::FieldFunction
            };
            self.bump_as(role);
        }
        if self.eat(T::Colon) {
            self.expect_as(T::Name, Role::MethodFunction);
        }
    }
}
