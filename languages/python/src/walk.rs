//! Share syntax observations with the semantic traversal where their order agrees.

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{
    Decorator, Expr, FString, InterpolatedStringElement, Pattern, Stmt, TString, TypeParam,
};

/// Syntax observations cannot affect binding, reachability, or semantic recursion.
pub(crate) trait Pass {
    const ENABLED: bool = true;
    fn body(&mut self, _body: &[Stmt]) {}
    fn stmt(&mut self, _stmt: &Stmt) {}
    fn expr(&mut self, _expr: &Expr) {}
    fn decorator(&mut self, _decorator: &Decorator) {}
    fn type_param(&mut self, _parameter: &TypeParam) {}
    fn pattern(&mut self, _pattern: &Pattern) {}
    fn f_string(&mut self, _string: &FString) {}
    fn t_string(&mut self, _string: &TString) {}
    fn interpolation(&mut self, _element: &InterpolatedStringElement) {}
    fn enter_annotation(&mut self) {}
    fn exit_annotation(&mut self) {}
}

impl Pass for () {
    const ENABLED: bool = false;
}

/// Syntax still covers conditions and branches skipped by semantic analysis.
pub(crate) fn syntax_body<P: Pass>(pass: &mut P, body: &[Stmt]) {
    if P::ENABLED {
        SyntaxWalker(pass).visit_body(body);
    }
}

pub(crate) fn syntax_expr<P: Pass>(pass: &mut P, expr: &Expr) {
    if P::ENABLED {
        SyntaxWalker(pass).visit_expr(expr);
    }
}

pub(crate) fn syntax_annotation(pass: &mut impl Pass, expr: &Expr) {
    SyntaxWalker(pass).visit_annotation(expr);
}

struct SyntaxWalker<'pass, P>(&'pass mut P);

impl<'ast, P: Pass> Visitor<'ast> for SyntaxWalker<'_, P> {
    fn visit_body(&mut self, body: &'ast [Stmt]) {
        self.0.body(body);
        visitor::walk_body(self, body);
    }

    fn visit_stmt(&mut self, stmt: &'ast Stmt) {
        self.0.stmt(stmt);
        visitor::walk_stmt(self, stmt);
    }

    fn visit_expr(&mut self, expr: &'ast Expr) {
        self.0.expr(expr);
        visitor::walk_expr(self, expr);
    }

    fn visit_annotation(&mut self, expr: &'ast Expr) {
        self.0.enter_annotation();
        visitor::walk_annotation(self, expr);
        self.0.exit_annotation();
    }

    fn visit_decorator(&mut self, decorator: &'ast Decorator) {
        self.0.decorator(decorator);
        visitor::walk_decorator(self, decorator);
    }

    fn visit_type_param(&mut self, parameter: &'ast TypeParam) {
        self.0.type_param(parameter);
        visitor::walk_type_param(self, parameter);
    }

    fn visit_pattern(&mut self, pattern: &'ast Pattern) {
        self.0.pattern(pattern);
        visitor::walk_pattern(self, pattern);
    }

    fn visit_f_string(&mut self, string: &'ast FString) {
        self.0.f_string(string);
        visitor::walk_f_string(self, string);
    }

    fn visit_t_string(&mut self, string: &'ast TString) {
        self.0.t_string(string);
        visitor::walk_t_string(self, string);
    }

    fn visit_interpolated_string_element(&mut self, element: &'ast InterpolatedStringElement) {
        self.0.interpolation(element);
        visitor::walk_interpolated_string_element(self, element);
    }
}
