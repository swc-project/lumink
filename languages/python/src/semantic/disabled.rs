//! AST-local server projection where the checker deliberately creates no facts.

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{ExceptHandler, Expr, ExprContext, Identifier, Pattern, Stmt};
use ruff_text_size::Ranged;

use super::scope::Bindings;
use super::{Fact, Kind};

pub(super) fn collect<'ast>(body: &'ast [Stmt], bindings: &mut Bindings<'ast>, in_class: bool) {
    Disabled { bindings, in_class }.visit_body(body);
}

struct Disabled<'ast, 'bindings> {
    bindings: &'bindings mut Bindings<'ast>,
    in_class: bool,
}

impl Disabled<'_, '_> {
    fn name(&mut self, name: &Identifier, kind: Kind) {
        self.bindings.direct(name.range, Fact::new(kind));
    }
}

impl<'ast> Visitor<'ast> for Disabled<'ast, '_> {
    fn visit_stmt(&mut self, stmt: &'ast Stmt) {
        let previous = self.in_class;
        match stmt {
            Stmt::ClassDef(stmt) => {
                self.name(&stmt.name, Kind::Class);
                if let Some(params) = &stmt.type_params {
                    for param in &params.type_params {
                        self.name(param.name(), Kind::TypeParameter);
                    }
                }
                self.in_class = true;
            }
            Stmt::FunctionDef(stmt) => {
                self.name(
                    &stmt.name,
                    if self.in_class {
                        Kind::Method
                    } else {
                        Kind::Function
                    },
                );
                if let Some(params) = &stmt.type_params {
                    for param in &params.type_params {
                        self.name(param.name(), Kind::TypeParameter);
                    }
                }
                for param in stmt.parameters.iter() {
                    self.bindings
                        .direct(param.name().range, Fact::parameter(param.name().as_str()));
                }
                self.in_class = false;
            }
            Stmt::Import(stmt) => {
                for alias in &stmt.names {
                    self.name(&alias.name, Kind::Namespace);
                    if let Some(name) = &alias.asname {
                        self.name(name, Kind::Namespace);
                    }
                }
            }
            Stmt::ImportFrom(stmt) => {
                if let Some(module) = &stmt.module {
                    self.name(module, Kind::Namespace);
                }
                for alias in &stmt.names {
                    self.name(&alias.name, Kind::Namespace);
                    if let Some(name) = &alias.asname {
                        self.name(name, Kind::Namespace);
                    }
                }
            }
            Stmt::With(stmt) => {
                for item in &stmt.items {
                    if let Some(target) = &item.optional_vars {
                        self.bindings
                            .direct(target.range(), Fact::new(Kind::Variable));
                    }
                }
            }
            _ => {}
        }
        visitor::walk_stmt(self, stmt);
        self.in_class = previous;
    }

    fn visit_expr(&mut self, expr: &'ast Expr) {
        match expr {
            Expr::Name(name) if name.ctx == ExprContext::Store => {
                self.bindings.direct(name.range, Fact::new(Kind::Variable))
            }
            Expr::Attribute(attr) => self.name(&attr.attr, Kind::Property),
            Expr::Named(named) => {
                self.visit_expr(&named.value);
                return;
            }
            _ => {}
        }
        visitor::walk_expr(self, expr);
    }

    fn visit_keyword(&mut self, keyword: &'ast ruff_python_ast::Keyword) {
        if let Some(name) = &keyword.arg {
            self.name(name, Kind::Parameter);
        }
        self.visit_expr(&keyword.value);
    }

    fn visit_except_handler(&mut self, handler: &'ast ExceptHandler) {
        let ExceptHandler::ExceptHandler(handler) = handler;
        if let Some(name) = &handler.name {
            self.name(name, Kind::Variable);
        }
        if let Some(expr) = &handler.type_ {
            self.visit_expr(expr);
        }
        self.visit_body(&handler.body);
    }

    fn visit_pattern(&mut self, pattern: &'ast Pattern) {
        if let Some(name) = pattern.capture_name() {
            self.name(name, Kind::Variable);
        }
        visitor::walk_pattern(self, pattern);
    }
}
