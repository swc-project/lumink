//! Bind declarations and uses without invoking a project or type checker.

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{
    BoolOp, Comprehension, Decorator, ExceptHandler, Expr, ExprContext, FString, Identifier,
    InterpolatedStringElement, ModModule, Parameters, Pattern, Stmt, TString, TypeParam,
    TypeParams,
};
use ruff_text_size::{Ranged, TextRange};

use super::evidence::Evidence;
use super::scope::{Bases, Bindings, Field, Occurrence, ScopeId, ScopeKind, Value};
use super::{Fact, Kind, declarations};
use crate::walk::{self, Pass};

pub(crate) struct Analysis<'ast> {
    bindings: Bindings<'ast>,
}

pub(crate) fn collect<'ast>(
    module: Option<&'ast ModModule>,
    syntax: &mut impl Pass,
) -> Analysis<'ast> {
    let mut visitor = Binder {
        bindings: Bindings::new(),
        scope: 0,
        syntax,
    };
    if let Some(module) = module {
        visitor.visit_body(&module.body);
    }
    Analysis {
        bindings: visitor.bindings,
    }
}

impl Analysis<'_> {
    pub(crate) fn resolve(self) -> Vec<(TextRange, Fact)> {
        let mut output = Vec::new();
        let mut evidence = Evidence::new(&self.bindings);
        for occurrence in &self.bindings.occurrences {
            let (range, fact) = match *occurrence {
                Occurrence::Direct(range, fact) => (range, Some(fact)),
                Occurrence::Attribute {
                    attr,
                    assigned,
                    scope,
                    order,
                } => (
                    attr.attr.range,
                    Some(evidence.attribute(attr, assigned, scope, order)),
                ),
                Occurrence::Definition(range, id) => (range, evidence.fact(id)),
                Occurrence::Reference {
                    range,
                    scope,
                    name,
                    order,
                } => {
                    let fact = match self.bindings.lookup(scope, name, order) {
                        Some(id) => evidence.fact(id),
                        None => declarations::lookup("builtins", name),
                    };
                    (range, fact)
                }
            };
            if let Some(fact) = fact {
                output.push((range, fact));
            }
        }
        output
    }
}

struct Binder<'ast, 'syntax, S> {
    bindings: Bindings<'ast>,
    scope: ScopeId,
    syntax: &'syntax mut S,
}

impl<'ast, S: Pass> Binder<'ast, '_, S> {
    fn nested(
        &mut self,
        kind: ScopeKind,
        body: Option<&'ast [Stmt]>,
        visit: impl FnOnce(&mut Self),
    ) {
        let parent = self.scope;
        self.scope = self.bindings.scope(parent, kind);
        if let Some(body) = body {
            let mut directives = Directives::default();
            directives.visit_body(body);
            self.bindings.scopes[self.scope].globals = directives.globals;
            self.bindings.scopes[self.scope].nonlocals = directives.nonlocals;
        }
        visit(self);
        self.scope = parent;
    }

    fn define(&mut self, name: &'ast Identifier, value: Value<'ast>, emit: bool) {
        let id = self.bindings.define(self.scope, name.as_str(), value);
        if emit {
            self.bindings.definition(name.range, id);
        }
    }

    fn direct(&mut self, range: TextRange, kind: Kind) {
        self.bindings.direct(range, Fact::new(kind));
    }

    fn target(&mut self, target: &'ast Expr, value: Value<'ast>) {
        match (target, value) {
            (Expr::Name(name), _) => {
                self.syntax.expr(target);
                let id = self.bindings.define(self.scope, name.id.as_str(), value);
                self.bindings.definition(name.range, id);
            }
            (Expr::Attribute(attr), Value::Expression { expr, .. }) => {
                self.syntax.expr(target);
                self.record_field(target, Field::Assignment(expr));
                self.bindings.attribute(attr, self.scope, Some(expr));
                self.visit_expr(&attr.value);
            }
            // Each unpacked name binds an individual element.
            _ => self.visit_expr(target),
        }
    }

    fn element(&mut self, target: &'ast Expr, iter: &'ast Expr, scope: ScopeId) {
        self.target(
            target,
            Value::Element {
                iter,
                scope,
                order: self.bindings.now(),
            },
        );
    }

    fn record_field(&mut self, target: &'ast Expr, value: Field<'ast>) {
        let Expr::Attribute(attr) = target else {
            return;
        };
        let Expr::Name(receiver) = attr.value.as_ref() else {
            return;
        };
        let Some(id) = self.bindings.lookup_now(self.scope, receiver.id.as_str()) else {
            return;
        };
        let Value::Receiver { class, .. } = self.bindings.value(id) else {
            return;
        };
        self.bindings.fields.insert(
            (class, attr.attr.as_str()),
            (self.scope, value, self.bindings.now()),
        );
    }

    fn defaults(&mut self, params: &'ast Parameters) {
        for param in params.iter() {
            if let Some(default) = param.default() {
                self.visit_expr(default);
            }
        }
    }

    fn annotations(&mut self, params: &'ast Parameters) {
        for param in params.iter() {
            if let Some(annotation) = param.annotation() {
                self.visit_annotation(annotation);
            }
        }
    }

    fn parameters(
        &mut self,
        params: &'ast Parameters,
        lambda: bool,
        owner: Option<(ScopeId, bool)>,
    ) {
        for (index, param) in params.iter().enumerate() {
            let name = param.name();
            let fact = Fact::parameter(name.as_str());
            let value = if lambda {
                Value::LambdaParameter
            } else if index == 0 && owner.is_some() {
                let (class, class_method) = owner.unwrap_or((0, false));
                Value::Receiver {
                    class,
                    class_method,
                    fact,
                }
            } else if param.is_variadic() {
                Value::Variadic {
                    mapping: params
                        .kwarg
                        .as_ref()
                        .is_some_and(|kwarg| kwarg.name == *name),
                    fact,
                }
            } else if let Some(annotation) = param.annotation() {
                Value::Annotated {
                    annotation,
                    scope: self.scope,
                    fact,
                }
            } else {
                Value::Fixed(fact)
            };
            self.define(name, value, !lambda);
        }
    }

    fn type_params(&mut self, params: Option<&'ast TypeParams>, emit: bool) {
        let Some(params) = params else { return };
        for param in &params.type_params {
            self.visit_type_param(param);
            self.define(
                param.name(),
                Value::Fixed(Fact::new(Kind::TypeParameter)),
                emit,
            );
        }
    }

    fn function(&mut self, function: &'ast ruff_python_ast::StmtFunctionDef) {
        let owner =
            (self.bindings.scopes[self.scope].kind == ScopeKind::Class).then_some(self.scope);
        let class_method = function.decorator_list.iter().any(|decorator| matches!(&decorator.expression, Expr::Name(name) if name.id == "classmethod"));
        let static_method = function.decorator_list.iter().any(|decorator| matches!(&decorator.expression, Expr::Name(name) if name.id == "staticmethod"));
        let owner = owner
            .filter(|_| !static_method)
            .map(|class| (class, class_method));
        let kind = if self.bindings.scopes[self.scope].kind == ScopeKind::Class {
            Kind::Method
        } else {
            Kind::Function
        };
        if self.bindings.scopes[self.scope].kind == ScopeKind::Class
            && function.decorator_list.iter().any(|decorator| matches!(&decorator.expression, Expr::Name(name) if name.id == "property" && self.bindings.lookup_now(self.scope, "property").is_none()))
        {
            self.bindings.properties.insert((self.scope, function.name.as_str()));
        }
        if self.bindings.scopes[self.scope].kind == ScopeKind::Class && function.decorator_list.iter().any(|decorator| {
            !matches!(&decorator.expression, Expr::Name(name) if matches!(name.id.as_str(), "property" | "classmethod" | "staticmethod") && self.bindings.lookup_now(self.scope, name.id.as_str()).is_none())
        }) {
            self.bindings.opaque_members.insert((self.scope, function.name.as_str()));
        }
        self.define(&function.name, Value::Fixed(Fact::new(kind)), true);
        for decorator in &function.decorator_list {
            self.visit_decorator(decorator);
        }
        // Defaults execute before parameters are introduced. Generic names and
        // annotations belong to the header scope, not the runtime body scope.
        self.defaults(&function.parameters);
        self.nested(ScopeKind::Annotation, None, |this| {
            this.type_params(function.type_params.as_deref(), true);
            this.annotations(&function.parameters);
            if let Some(returns) = &function.returns {
                this.visit_annotation(returns);
            }
            this.nested(ScopeKind::Function, Some(&function.body), |this| {
                this.parameters(&function.parameters, false, owner);
                this.visit_body(&function.body);
            });
        });
    }

    fn class(&mut self, class: &'ast ruff_python_ast::StmtClassDef) {
        let class_scope = self.bindings.scope(self.scope, ScopeKind::Class);
        self.define(&class.name, Value::Class(class_scope), true);
        for decorator in &class.decorator_list {
            self.visit_decorator(decorator);
        }
        self.nested(ScopeKind::Annotation, None, |this| {
            this.type_params(class.type_params.as_deref(), true);
            if let Some(arguments) = &class.arguments {
                for base in &arguments.args {
                    this.visit_expr(base);
                }
                // Only call arguments introduce parameter labels.
                for keyword in &arguments.keywords {
                    this.visit_expr(&keyword.value);
                }
            }
            let annotation_scope = this.scope;
            this.bindings.scopes[class_scope].parent = Some(annotation_scope);
            if let Some(arguments) = &class.arguments {
                this.bindings.bases.insert(
                    class_scope,
                    Bases {
                        scope: annotation_scope,
                        order: this.bindings.now(),
                        expressions: arguments.args.iter().collect(),
                    },
                );
            }
            this.scope = class_scope;
            this.visit_body(&class.body);
            this.scope = annotation_scope;
        });
    }

    fn import(&mut self, stmt: &'ast ruff_python_ast::StmtImport) {
        for alias in &stmt.names {
            let module = alias.name.as_str();
            let local = alias
                .asname
                .as_ref()
                .map(Identifier::as_str)
                .unwrap_or_else(|| module.split('.').next().unwrap_or(module));
            self.bindings.define(
                self.scope,
                local,
                Value::Module(if alias.asname.is_some() {
                    module
                } else {
                    module.split('.').next().unwrap_or(module)
                }),
            );
            let mut fact = Fact::new(Kind::Namespace);
            if !module.contains('.')
                && matches!(module, "builtins" | "typing" | "typing_extensions")
            {
                fact.modifiers |= super::DEFAULT_LIBRARY;
            }
            self.bindings.direct(alias.name.range, fact);
            if let Some(name) = &alias.asname {
                self.bindings.direct(name.range, fact);
            }
        }
    }

    fn import_from(&mut self, stmt: &'ast ruff_python_ast::StmtImportFrom) {
        let module = stmt.module.as_ref().map_or("", Identifier::as_str);
        if let Some(module) = &stmt.module {
            self.direct(module.range, Kind::Namespace);
        }
        for alias in &stmt.names {
            if alias.name.as_str() == "*" {
                self.direct(alias.name.range, Kind::Namespace);
                continue;
            }
            let local = alias.asname.as_ref().unwrap_or(&alias.name);
            // A standalone module has no parent package to resolve.
            let value = if stmt.level > 1 {
                Value::Unknown
            } else {
                Value::Import {
                    module,
                    member: alias.name.as_str(),
                    renamed: alias.asname.is_some(),
                }
            };
            let id = self.bindings.define(self.scope, local.as_str(), value);
            let fact = self
                .bindings
                .basic_fact(id)
                .unwrap_or(Fact::new(Kind::Namespace));
            self.bindings.direct(alias.name.range, fact);
            if let Some(name) = &alias.asname {
                self.bindings.direct(name.range, fact);
            }
        }
    }

    fn comprehension(&mut self, generators: &'ast [Comprehension], visit: impl FnOnce(&mut Self)) {
        let Some((first, rest)) = generators.split_first() else {
            visit(self);
            return;
        };
        self.visit_expr(&first.iter);
        let outer = self.scope;
        self.nested(ScopeKind::Comprehension, None, |this| {
            this.element(&first.target, &first.iter, outer);
            for condition in &first.ifs {
                this.visit_expr(condition);
            }
            for generator in rest {
                this.visit_expr(&generator.iter);
                this.element(&generator.target, &generator.iter, this.scope);
                for condition in &generator.ifs {
                    this.visit_expr(condition);
                }
            }
            visit(this);
        });
    }
}

impl<'ast, S: Pass> Visitor<'ast> for Binder<'ast, '_, S> {
    fn visit_body(&mut self, body: &'ast [Stmt]) {
        self.syntax.body(body);
        visitor::walk_body(self, body);
    }

    fn visit_pattern(&mut self, pattern: &'ast Pattern) {
        self.syntax.pattern(pattern);
        visitor::walk_pattern(self, pattern);
        if let Some(name) = pattern.capture_name() {
            self.define(name, Value::Fixed(Fact::new(Kind::Variable)), true);
        }
    }

    fn visit_stmt(&mut self, stmt: &'ast Stmt) {
        self.syntax.stmt(stmt);
        match stmt {
            Stmt::FunctionDef(function) => self.function(function),
            Stmt::ClassDef(class) => self.class(class),
            Stmt::Assign(assign) => {
                self.visit_expr(&assign.value);
                let order = self.bindings.now();
                for target in &assign.targets {
                    let fallback = match target {
                        Expr::Name(name) if assign.targets.len() == 1 => {
                            Fact::assignment(name.id.as_str())
                        }
                        _ => Fact::new(Kind::Variable),
                    };
                    self.target(
                        target,
                        Value::Expression {
                            expr: &assign.value,
                            scope: self.scope,
                            order,
                            fallback,
                        },
                    );
                }
            }
            Stmt::AnnAssign(assign) => {
                if let Some(value) = &assign.value {
                    self.visit_expr(value);
                }
                self.visit_annotation(&assign.annotation);
                if let Expr::Name(name) = assign.target.as_ref() {
                    self.bindings.define(
                        self.scope,
                        name.id.as_str(),
                        Value::Annotated {
                            annotation: &assign.annotation,
                            scope: self.scope,
                            fact: Fact::assignment(name.id.as_str()),
                        },
                    );
                    self.direct(name.range, Kind::Variable);
                } else {
                    self.record_field(&assign.target, Field::Annotation(&assign.annotation));
                    self.visit_expr(&assign.target);
                }
            }
            Stmt::AugAssign(assign) => {
                self.visit_expr(&assign.value);
                self.visit_expr(&assign.target);
            }
            Stmt::TypeAlias(alias) => {
                self.nested(ScopeKind::TypeAlias, None, |this| {
                    this.type_params(alias.type_params.as_deref(), false);
                    this.visit_expr(&alias.value);
                });
                if let Expr::Name(name) = alias.name.as_ref() {
                    let id = self.bindings.define(
                        self.scope,
                        name.id.as_str(),
                        Value::Fixed(Fact::new(Kind::Interface)),
                    );
                    self.bindings.definition(name.range, id);
                }
            }
            Stmt::Import(stmt) => self.import(stmt),
            Stmt::ImportFrom(stmt) => self.import_from(stmt),
            Stmt::For(stmt) => {
                self.visit_expr(&stmt.iter);
                self.element(&stmt.target, &stmt.iter, self.scope);
                let checkpoint = self.bindings.checkpoint();
                self.visit_body(&stmt.body);
                let writes = self.bindings.rollback(checkpoint);
                self.bindings.merge(vec![writes], true);
                self.visit_body(&stmt.orelse);
            }
            Stmt::While(stmt) => {
                self.visit_expr(&stmt.test);
                if super::reachability::condition(&stmt.test) == Some(false) {
                    let in_class = self.bindings.scopes[self.scope].kind == ScopeKind::Class;
                    super::disabled::collect(&stmt.body, &mut self.bindings, in_class);
                    walk::syntax_body(self.syntax, &stmt.body);
                } else {
                    let checkpoint = self.bindings.checkpoint();
                    self.visit_body(&stmt.body);
                    let writes = self.bindings.rollback(checkpoint);
                    self.bindings.merge(vec![writes], true);
                }
                self.visit_body(&stmt.orelse);
            }
            Stmt::If(stmt) => {
                let checkpoint = self.bindings.checkpoint();
                let mut branches = Vec::new();
                let in_class = self.bindings.scopes[self.scope].kind == ScopeKind::Class;
                for branch in super::reachability::branches(stmt) {
                    if branch.test_reachable
                        && let Some(test) = branch.test
                    {
                        self.visit_expr(test);
                    } else if let Some(test) = branch.test {
                        walk::syntax_expr(self.syntax, test);
                    }
                    if branch.body_reachable {
                        let mark = self.bindings.guards.len();
                        if let Some(test) = branch.test {
                            self.bindings.guard(self.scope, test, true);
                        }
                        self.visit_body(branch.body);
                        branches.push(self.bindings.rollback(checkpoint));
                        self.bindings.restore_guards(mark);
                    } else {
                        super::disabled::collect(branch.body, &mut self.bindings, in_class);
                        walk::syntax_body(self.syntax, branch.body);
                    }
                }
                self.bindings.merge(branches, false);
            }
            Stmt::Try(stmt) => {
                let checkpoint = self.bindings.checkpoint();
                self.visit_body(&stmt.body);
                self.visit_body(&stmt.orelse);
                let mut branches = vec![self.bindings.rollback(checkpoint)];
                for handler in &stmt.handlers {
                    self.visit_except_handler(handler);
                    branches.push(self.bindings.rollback(checkpoint));
                }
                self.bindings.merge(branches, false);
                self.visit_body(&stmt.finalbody);
            }
            Stmt::With(stmt) => {
                for item in &stmt.items {
                    self.visit_expr(&item.context_expr);
                    if let Some(target) = &item.optional_vars {
                        self.direct(target.range(), Kind::Variable);
                        if let Expr::Name(name) = target.as_ref() {
                            self.bindings.define(
                                self.scope,
                                name.id.as_str(),
                                Value::Expression {
                                    expr: &item.context_expr,
                                    scope: self.scope,
                                    order: self.bindings.now(),
                                    fallback: Fact::new(Kind::Variable),
                                },
                            );
                        } else {
                            self.visit_expr(target);
                        }
                    }
                }
                self.visit_body(&stmt.body);
            }
            Stmt::Global(_) | Stmt::Nonlocal(_) => {}
            _ => visitor::walk_stmt(self, stmt),
        }
    }

    fn visit_expr(&mut self, expr: &'ast Expr) {
        self.syntax.expr(expr);
        match expr {
            Expr::Name(name) if name.ctx == ExprContext::Store => {
                let id = self.bindings.define(
                    self.scope,
                    name.id.as_str(),
                    Value::Fixed(Fact::new(Kind::Variable)),
                );
                self.bindings.definition(name.range, id);
            }
            Expr::Name(name) => self
                .bindings
                .reference(name.range, self.scope, name.id.as_str()),
            Expr::Attribute(attr) => {
                self.bindings.attribute(attr, self.scope, None);
                self.visit_expr(&attr.value);
            }
            Expr::If(condition) => {
                self.visit_expr(&condition.test);
                let mark = self.bindings.guards.len();
                for (branch, truth) in [(&condition.body, true), (&condition.orelse, false)] {
                    self.bindings.guard(self.scope, &condition.test, truth);
                    self.visit_expr(branch);
                    self.bindings.restore_guards(mark);
                }
            }
            Expr::BoolOp(logical) => {
                let mark = self.bindings.guards.len();
                for (index, value) in logical.values.iter().enumerate() {
                    self.visit_expr(value);
                    if index + 1 < logical.values.len() {
                        self.bindings
                            .guard(self.scope, value, logical.op == BoolOp::And);
                    }
                }
                self.bindings.restore_guards(mark);
            }
            Expr::Lambda(lambda) => {
                if let Some(params) = &lambda.parameters {
                    self.defaults(params);
                }
                self.nested(ScopeKind::Lambda, None, |this| {
                    if let Some(params) = &lambda.parameters {
                        this.parameters(params, true, None);
                    }
                    this.visit_expr(&lambda.body);
                });
            }
            Expr::ListComp(comp) => {
                self.comprehension(&comp.generators, |this| this.visit_expr(&comp.elt))
            }
            Expr::SetComp(comp) => {
                self.comprehension(&comp.generators, |this| this.visit_expr(&comp.elt))
            }
            Expr::Generator(comp) => {
                self.comprehension(&comp.generators, |this| this.visit_expr(&comp.elt))
            }
            Expr::DictComp(comp) => self.comprehension(&comp.generators, |this| {
                if let Some(key) = &comp.key {
                    this.visit_expr(key);
                }
                this.visit_expr(&comp.value);
            }),
            Expr::Named(named) => {
                self.visit_expr(&named.value);
                let previous = self.scope;
                while self.bindings.scopes[self.scope].kind == ScopeKind::Comprehension {
                    let Some(parent) = self.bindings.scopes[self.scope].parent else {
                        break;
                    };
                    self.scope = parent;
                }
                self.target(
                    &named.target,
                    Value::Expression {
                        expr: &named.value,
                        scope: previous,
                        order: self.bindings.now(),
                        fallback: Fact::new(Kind::Variable),
                    },
                );
                self.scope = previous;
            }
            _ => visitor::walk_expr(self, expr),
        }
    }

    fn visit_keyword(&mut self, keyword: &'ast ruff_python_ast::Keyword) {
        if let Some(name) = &keyword.arg {
            self.direct(name.range, Kind::Parameter);
        }
        self.visit_expr(&keyword.value);
    }

    fn visit_except_handler(&mut self, handler: &'ast ExceptHandler) {
        let ExceptHandler::ExceptHandler(handler) = handler;
        if let Some(expr) = &handler.type_ {
            self.visit_expr(expr);
        }
        if let Some(name) = &handler.name {
            self.define(name, Value::Fixed(Fact::new(Kind::Variable)), true);
        }
        self.visit_body(&handler.body);
    }

    fn visit_type_param(&mut self, param: &'ast TypeParam) {
        self.syntax.type_param(param);
        visitor::walk_type_param(self, param);
    }

    fn visit_annotation(&mut self, expr: &'ast Expr) {
        self.syntax.enter_annotation();
        visitor::walk_annotation(self, expr);
        self.syntax.exit_annotation();
    }

    fn visit_decorator(&mut self, decorator: &'ast Decorator) {
        self.syntax.decorator(decorator);
        visitor::walk_decorator(self, decorator);
    }

    fn visit_f_string(&mut self, string: &'ast FString) {
        self.syntax.f_string(string);
        visitor::walk_f_string(self, string);
    }

    fn visit_t_string(&mut self, string: &'ast TString) {
        self.syntax.t_string(string);
        visitor::walk_t_string(self, string);
    }

    fn visit_interpolated_string_element(&mut self, element: &'ast InterpolatedStringElement) {
        self.syntax.interpolation(element);
        visitor::walk_interpolated_string_element(self, element);
    }
}

#[derive(Default)]
struct Directives<'ast> {
    globals: std::collections::HashSet<&'ast str>,
    nonlocals: std::collections::HashSet<&'ast str>,
}

impl<'ast> Visitor<'ast> for Directives<'ast> {
    fn visit_stmt(&mut self, stmt: &'ast Stmt) {
        match stmt {
            Stmt::Global(stmt) => self
                .globals
                .extend(stmt.names.iter().map(Identifier::as_str)),
            Stmt::Nonlocal(stmt) => self
                .nonlocals
                .extend(stmt.names.iter().map(Identifier::as_str)),
            Stmt::ClassDef(_) | Stmt::FunctionDef(_) => {}
            Stmt::If(stmt) => {
                for branch in super::reachability::branches(stmt) {
                    if branch.body_reachable {
                        self.visit_body(branch.body);
                    }
                }
            }
            Stmt::While(stmt) if super::reachability::condition(&stmt.test) == Some(false) => {
                self.visit_body(&stmt.orelse)
            }
            _ => visitor::walk_stmt(self, stmt),
        }
    }
    fn visit_expr(&mut self, _: &'ast Expr) {}
}
