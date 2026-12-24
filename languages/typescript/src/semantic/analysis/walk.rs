//! Traverse the AST and collect facts in source order.

use super::state::{DeclaredFunction, PendingReference};

use super::super::facts::{
    Occurrence, OccurrenceContext, OccurrenceProvenance, OccurrenceRole, SymbolKind,
    SymbolModifiers,
};
use super::super::type_view::{Owner, OwnerSide};
use super::Analysis;
use super::ast_helpers::{nodes, span_key};
use crate::walk::Pass;
use swc_next_ecma_ast::{
    FunctionType, GetSpan, IdentifierReference, LogicalOperator, NodeKindData, TsTypeData,
};
use swc_next_ecma_semantic::SymbolFlags;

impl<'semantic, 'ast> Analysis<'semantic, 'ast> {
    pub(super) fn this_owner(&self) -> Option<Owner> {
        self.walk.this_scopes.last().and_then(|&(_, owner)| owner)
    }

    pub(super) fn push_this_scope(&mut self, owner: Option<Owner>) {
        if self.this_owner() != owner {
            self.walk.this_scopes.push((self.walk.parents.len(), owner));
        }
    }

    pub(super) fn push_class_this_side(&mut self, is_static: bool) {
        let side = if is_static {
            OwnerSide::Static
        } else {
            OwnerSide::Instance
        };
        if let Some(owner) = self.this_owner()
            && owner.side != OwnerSide::Object
        {
            self.push_this_scope(Some(owner.with_side(side)));
        }
    }
}

impl Pass for Analysis<'_, '_> {
    fn enter(&mut self, node: NodeKindData) {
        if self.inside_markup(node) {
            return;
        }
        // Names see the enclosing frame directly. Literal payloads are queried
        // by shape inference; neither needs its own semantic traversal frame.
        match node {
            NodeKindData::BindingIdentifier(node) => self.classify_binding(node),
            NodeKindData::IdentifierName(node) => self.classify_identifier_name(node),
            NodeKindData::PrivateIdentifier(node) => self.classify_private_identifier(node),
            NodeKindData::IdentifierReference(node) => self.collect_reference(node),
            _ if !is_leaf(node) => self.enter_node(node),
            _ => {}
        }
    }

    fn exit(&mut self, node: NodeKindData) {
        if !is_leaf(node) && !self.inside_markup(node) {
            self.leave_node(node);
        }
    }
}

fn is_leaf(node: NodeKindData) -> bool {
    matches!(
        node,
        NodeKindData::BindingIdentifier(_)
            | NodeKindData::IdentifierName(_)
            | NodeKindData::PrivateIdentifier(_)
            | NodeKindData::JsxIdentifier(_)
            | NodeKindData::IdentifierReference(_)
            | NodeKindData::StringLiteral(_)
            | NodeKindData::NumericLiteral(_)
            | NodeKindData::BigIntLiteral(_)
            | NodeKindData::BooleanLiteral(_)
            | NodeKindData::NullLiteral(_)
            | NodeKindData::RegExpLiteral(_)
            | NodeKindData::TemplateElement(_)
    )
}

impl Analysis<'_, '_> {
    // JSX spread attributes stay in markup. Only an expression container
    // or spread child reopens semantic highlighting inside an element.
    fn inside_markup(&self, node: NodeKindData) -> bool {
        self.walk.jsx_contexts.last() == Some(&true)
            && !matches!(
                node,
                NodeKindData::JsxElement(_)
                    | NodeKindData::JsxFragment(_)
                    | NodeKindData::JsxExpressionContainer(_)
                    | NodeKindData::JsxSpreadChild(_)
            )
    }

    fn collect_reference(&mut self, identifier: IdentifierReference) {
        let Some(reference_id) = self.binder.reference_of(identifier.node_id()) else {
            return;
        };
        self.observe_guarded_write(identifier, reference_id);
        if let Some(symbol) = self.binder.reference(reference_id).resolution().symbol() {
            self.narrowing
                .record_reference(identifier.node_id(), symbol);
        }
        let called = match self.walk.parents.last().copied() {
            Some(NodeKindData::CallExpression(call)) => call
                .callee(self.ast)
                .as_identifier_reference(self.ast)
                .is_some_and(|callee| callee.span(self.ast) == identifier.span(self.ast)),
            _ => false,
        };
        self.pending.references.push(PendingReference {
            span: identifier.span(self.ast),
            reference_id,
            space: self.reference_space(reference_id),
            called,
            non_callable: self.narrowing.is_active()
                && self
                    .binder
                    .reference(reference_id)
                    .resolution()
                    .symbol()
                    .is_some_and(|symbol| self.narrowing.is_non_callable(symbol)),
        });
    }

    fn enter_node(&mut self, kind: NodeKindData) {
        self.narrowing.enter(kind);
        match kind {
            NodeKindData::SwitchStatement(switch) => self.collect_switch_branches(switch),
            NodeKindData::IfStatement(statement) => {
                self.collect_comparison_branch(
                    statement.test(self.ast),
                    statement.consequent(self.ast).node_id(),
                );
            }
            NodeKindData::WhileStatement(statement) => {
                self.collect_comparison_branch(
                    statement.test(self.ast),
                    statement.body(self.ast).node_id(),
                );
            }
            NodeKindData::ConditionalExpression(expression) => {
                self.collect_comparison_branch(
                    expression.test(self.ast),
                    expression.consequent(self.ast).node_id(),
                );
            }
            NodeKindData::LogicalExpression(expression)
                if expression.operator(self.ast) == LogicalOperator::And =>
            {
                self.collect_comparison_branch(
                    expression.left(self.ast),
                    expression.right(self.ast).node_id(),
                );
            }
            NodeKindData::JsxElement(_) | NodeKindData::JsxFragment(_) => {
                self.walk.jsx_contexts.push(true);
            }
            NodeKindData::JsxExpressionContainer(_) | NodeKindData::JsxSpreadChild(_) => {
                self.walk.jsx_contexts.push(false)
            }
            _ => {}
        }
        match kind {
            NodeKindData::TsAsExpression(assertion) => {
                self.classify_const_assertion(assertion.type_annotation(self.ast));
            }
            NodeKindData::TsTypeAssertion(assertion) => {
                self.classify_const_assertion(assertion.type_annotation(self.ast));
            }
            NodeKindData::VariableDeclarator(declaration) => {
                self.collect_variable_facts(declaration);
            }
            NodeKindData::ForOfStatement(statement) => self.collect_iteration_bindings(statement),
            NodeKindData::FormalParameter(parameter) => self.collect_parameter_facts(parameter),
            NodeKindData::FormalParameterRest(parameter) => {
                self.collect_rest_parameter_facts(parameter);
            }
            NodeKindData::TsTypeAliasDeclaration(declaration) => {
                self.collect_type_alias_facts(declaration);
            }
            NodeKindData::TsInterfaceDeclaration(declaration) => {
                self.collect_interface_facts(declaration);
            }
            NodeKindData::TsImportEqualsDeclaration(declaration)
                if matches!(
                    self.walk.parents.last(),
                    Some(NodeKindData::TsModuleBlock(_))
                ) =>
            {
                let ast = self.ast;
                let id = declaration.id(ast);
                if let Some(reference) = declaration
                    .module_reference(ast)
                    .as_ts_external_module_reference(ast)
                    && let Some(name) = ast.get_wtf8(reference.expression(ast).value(ast)).as_str()
                    && let Some(symbol) = self.binder.symbol_of(id.node_id())
                {
                    self.pending
                        .ambient_imports
                        .push((symbol, name, id.span(ast)));
                }
            }
            NodeKindData::TsTypeParameter(parameter) => {
                if let Some(constraint) = parameter.constraint(self.ast)
                    && let Some(symbol) = self.binder.symbol_of(parameter.name(self.ast).node_id())
                {
                    self.types
                        .type_parameter_constraints
                        .insert(symbol, constraint);
                }
            }
            NodeKindData::TsTypeLiteral(literal) => self.collect_type_literal_owner(literal),
            NodeKindData::TsTupleType(tuple) => {
                if let Some(rest) =
                    nodes(self.ast, tuple.element_types(self.ast)).position(|element| {
                        element.as_ts_type(self.ast).is_some_and(|ty| {
                            matches!(self.ast.ts_type_data(ty), TsTypeData::TsRestType(_))
                        })
                    })
                {
                    self.types.tuple_prefixes.insert(tuple.node_id(), rest);
                }
            }
            NodeKindData::ClassBody(_) => self.walk.private_scopes.push(Default::default()),
            NodeKindData::Class(class) => {
                let owner = class
                    .id(self.ast)
                    .and_then(|identifier| self.binder.symbol_of(identifier.node_id()))
                    .or_else(|| {
                        self.types
                            .class_expression_owners
                            .get(&span_key(class.span(self.ast)))
                            .copied()
                    })
                    .map(|symbol| Owner::symbol(symbol, OwnerSide::Instance));
                self.push_this_scope(owner);
                self.collect_class_facts(class);
            }
            NodeKindData::Function(function) => {
                match self.walk.parents.last().copied() {
                    Some(NodeKindData::MethodDefinition(_)) => {}
                    Some(NodeKindData::ObjectProperty(property))
                        if property.value(self.ast).as_function(self.ast) == Some(function) =>
                    {
                        let owner = self.walk.parents.iter().rev().nth(1).and_then(|parent| {
                            let NodeKindData::ObjectExpression(object) = parent else {
                                return None;
                            };
                            let key = span_key(object.span(self.ast));
                            if let Some(&symbol) = self.types.object_expression_owners.get(&key) {
                                Some(Owner::symbol(symbol, OwnerSide::Object))
                            } else {
                                self.types
                                    .object_literal_owners
                                    .get(&key)
                                    .copied()
                                    .map(|shape| Owner::anonymous(shape, OwnerSide::Object))
                            }
                        });
                        self.push_this_scope(owner);
                    }
                    _ => self.push_this_scope(None),
                }
                self.collect_function_type_parameters(DeclaredFunction {
                    id: function.id(self.ast),
                    type_parameters: function.type_parameters(self.ast),
                    params: function.params(self.ast),
                    return_type: function.return_type(self.ast),
                    body: (!function.r#async(self.ast) && !function.generator(self.ast))
                        .then(|| function.body(self.ast)),
                    eligible: function.function_type(self.ast) == FunctionType::FunctionDeclaration
                        && !function.r#async(self.ast)
                        && !function.generator(self.ast)
                        && function.this_param(self.ast).is_none(),
                });
            }
            NodeKindData::TsFunction(function) => {
                self.collect_function_type_parameters(DeclaredFunction {
                    id: function.id(self.ast),
                    type_parameters: function.type_parameters(self.ast),
                    params: function.params(self.ast),
                    return_type: function.return_type(self.ast),
                    body: None,
                    eligible: !function.r#async(self.ast)
                        && !function.generator(self.ast)
                        && function.this_param(self.ast).is_none(),
                });
            }
            NodeKindData::MethodDefinition(method) => {
                self.push_class_this_side(method.r#static(self.ast))
            }
            NodeKindData::FunctionBody(_) => self.walk.return_scopes.push(Vec::new()),
            NodeKindData::ReturnStatement(statement) => {
                if let Some(returns) = self.walk.return_scopes.last_mut() {
                    returns.push(statement.argument(self.ast));
                }
            }
            NodeKindData::PropertyDefinition(property) => {
                self.push_class_this_side(property.r#static(self.ast))
            }
            NodeKindData::StaticBlock(_) => self.push_class_this_side(true),
            NodeKindData::ObjectExpression(object) => {
                self.collect_object_members(object);
            }
            NodeKindData::MemberExpression(member) => self.collect_member_access(member),
            NodeKindData::CallExpression(call) => self.collect_contextual_arguments(call),
            NodeKindData::NewExpression(new) => self.collect_contextual_constructor(new),
            NodeKindData::AssignmentExpression(assignment) => {
                self.collect_assignment_pattern(assignment);
                self.collect_contextual_assignment(assignment);
            }
            NodeKindData::TsTypeQuery(type_query) => {
                if let Some(owner) = self.this_owner() {
                    self.types
                        .type_query_owners
                        .insert(type_query.node_id(), owner);
                }
            }
            NodeKindData::TsQualifiedName(name) => self.collect_qualified_name(name),
            NodeKindData::ThisExpression(expression)
                if matches!(
                    self.walk.parents.last(),
                    Some(NodeKindData::TsTypeQuery(_) | NodeKindData::TsQualifiedName(_))
                ) && let Some(symbol) = self.this_owner().and_then(Owner::symbol_id)
                    && self
                        .binder
                        .symbol(symbol)
                        .flags
                        .contains(SymbolFlags::CLASS) =>
            {
                self.record_occurrence(
                    40,
                    Occurrence {
                        span: expression.span(self.ast).into(),
                        symbol: self.symbol_ids.get(symbol).copied(),
                        kind: SymbolKind::Class,
                        modifiers: SymbolModifiers::default(),
                        role: OccurrenceRole::Reference,
                        context: OccurrenceContext::Type,
                        provenance: OccurrenceProvenance::Binding,
                    },
                );
            }
            NodeKindData::TsThisParameter(parameter) => self.classify_this_parameter(parameter),
            _ => {}
        }
        self.walk.parents.push(kind);
    }

    fn leave_node(&mut self, kind: NodeKindData) {
        if let NodeKindData::AssignmentExpression(assignment) = kind {
            self.finish_guarded_assignment(assignment);
        }
        self.narrowing.leave(kind);
        self.walk.parents.pop();
        if self
            .walk
            .this_scopes
            .last()
            .is_some_and(|&(depth, _)| depth == self.walk.parents.len())
        {
            self.walk.this_scopes.pop();
        }
        match kind {
            NodeKindData::ClassBody(_) => self.finish_private_scope(),
            NodeKindData::JsxElement(_)
            | NodeKindData::JsxFragment(_)
            | NodeKindData::JsxExpressionContainer(_)
            | NodeKindData::JsxSpreadChild(_) => {
                self.walk.jsx_contexts.pop();
            }
            NodeKindData::FunctionBody(body) => {
                if let Some(returns) = self.walk.return_scopes.pop() {
                    self.types.body_returns.insert(body.node_id(), returns);
                }
            }
            _ => {}
        }
    }
}
