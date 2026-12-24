//! Resolve expression values and member paths from local syntax facts.

use super::state::{MemberResolution, MemberStep, ResultSource};

use super::super::builtins::Builtin;
use super::super::type_view::{
    ElementSource, Owner, OwnerSide, Substitution, TypeSummary, TypeView,
};
use super::Analysis;
use super::ast_helpers::{inner_expression, span_key};
use super::calls::function_result_source;
use super::query::TypeQuery;
use super::types::combine_result_types;
use std::borrow::Cow;
use swc_next_ecma_ast::{
    self as ast, ArrowFunctionExpression, Class, ConditionalExpression, Expr, ExprData, Function,
    GetSpan, IdentifierName, IdentifierReference, MemberExpression, ObjectExpression,
    SequenceExpression,
};

impl<'semantic, 'ast> Analysis<'semantic, 'ast> {
    pub(super) fn expression_type(&self, expression: Expr, this_owner: Option<Owner>) -> TypeView {
        self.expression_type_with_substitution(
            expression,
            this_owner,
            &Vec::new(),
            &TypeQuery::new(),
        )
    }

    pub(super) fn expression_type_with_substitution(
        &self,
        expression: Expr,
        this_owner: Option<Owner>,
        substitution: &Substitution,
        query: &TypeQuery<'ast>,
    ) -> TypeView {
        match self.ast.expr_data(inner_expression(self.ast, expression)) {
            ExprData::IdentifierReference(identifier) => {
                self.identifier_expression_type(identifier, substitution, query)
            }
            ExprData::ObjectExpression(object) => self.object_expression_type(object, substitution),
            _ if !query.spend() => TypeView::Unknown,
            ExprData::MemberExpression(member) => {
                self.member_expression_type(member, this_owner, substitution, query)
            }
            ExprData::ThisExpression(_) => Self::this_expression_type(this_owner, substitution),
            ExprData::NullLiteral(_) => TypeView::Nullish,
            ExprData::ChainExpression(chain) => {
                let result = self.expression_type_with_substitution(
                    chain.expression(self.ast),
                    this_owner,
                    substitution,
                    query,
                );
                combine_result_types(vec![result, TypeView::Nullish])
            }
            ExprData::StringLiteral(literal) => self.string_literal_type(literal),
            ExprData::TemplateLiteral(_) => self.intrinsic_instance(Builtin::String),
            ExprData::NumericLiteral(_) => self.intrinsic_instance(Builtin::Number),
            ExprData::BigIntLiteral(_) => self.intrinsic_instance(Builtin::BigInt),
            ExprData::RegExpLiteral(_) => self.intrinsic_instance(Builtin::RegExp),
            ExprData::BinaryExpression(binary) if numeric_binary(binary.operator(self.ast)) => {
                self.numeric_expression_type(expression, this_owner, substitution, query)
            }
            ExprData::UnaryExpression(unary)
                if matches!(
                    unary.operator(self.ast),
                    ast::UnaryOperator::Negate
                        | ast::UnaryOperator::Positive
                        | ast::UnaryOperator::BitwiseNot
                ) =>
            {
                self.numeric_expression_type(expression, this_owner, substitution, query)
            }
            ExprData::ArrayExpression(array) => TypeView::Array {
                element: Some(ElementSource::Literal(array, this_owner)),
                substitution: query.clone_substitution(substitution),
                readonly: false,
            },
            ExprData::LogicalExpression(logical)
                if matches!(
                    logical.operator(self.ast),
                    ast::LogicalOperator::Or | ast::LogicalOperator::NullishCoalescing
                ) =>
            {
                self.alternative_expression_types(expression, this_owner, substitution, query)
            }
            ExprData::AssignmentExpression(assignment)
                if matches!(
                    assignment.operator(self.ast),
                    ast::AssignmentOperator::Assign
                        | ast::AssignmentOperator::LogicalOrAssign
                        | ast::AssignmentOperator::NullishAssign
                ) =>
            {
                self.alternative_expression_types(expression, this_owner, substitution, query)
            }
            ExprData::Super(_) => self.super_expression_type(this_owner, substitution, query),
            ExprData::CallExpression(call) => {
                self.call_expression_type(call, this_owner, substitution, query)
            }
            ExprData::NewExpression(new) => {
                self.new_expression_type(new, this_owner, substitution, query)
            }
            ExprData::ArrowFunctionExpression(function) => {
                self.arrow_expression_type(function, this_owner, substitution, query)
            }
            ExprData::Function(function) => {
                self.function_expression_type(function, this_owner, substitution, query)
            }
            ExprData::Class(class) => self.class_expression_type(class, substitution, query),
            ExprData::ConditionalExpression(conditional) => {
                self.conditional_expression_type(conditional, this_owner, substitution, query)
            }
            ExprData::SequenceExpression(sequence) => {
                self.sequence_expression_type(sequence, this_owner, substitution, query)
            }
            ExprData::TsAsExpression(assertion) => {
                self.type_view_from_type(assertion.type_annotation(self.ast), substitution, query)
            }
            ExprData::TsTypeAssertion(assertion) => {
                self.type_view_from_type(assertion.type_annotation(self.ast), substitution, query)
            }
            _ => TypeView::Unknown,
        }
    }

    fn numeric_expression_type(
        &self,
        expression: Expr,
        owner: Option<Owner>,
        substitution: &Substitution,
        query: &TypeQuery<'ast>,
    ) -> TypeView {
        let mut pending = vec![expression];
        while let Some(expression) = pending.pop() {
            if !query.spend() {
                return TypeView::Unknown;
            }
            match self.ast.expr_data(inner_expression(self.ast, expression)) {
                ExprData::BinaryExpression(binary) if numeric_binary(binary.operator(self.ast)) => {
                    pending.push(binary.left(self.ast));
                    pending.push(binary.right(self.ast));
                }
                ExprData::UnaryExpression(unary)
                    if matches!(
                        unary.operator(self.ast),
                        ast::UnaryOperator::Negate
                            | ast::UnaryOperator::Positive
                            | ast::UnaryOperator::BitwiseNot
                    ) =>
                {
                    pending.push(unary.argument(self.ast))
                }
                _ => {
                    let value = self.expression_type_with_substitution(
                        expression,
                        owner,
                        substitution,
                        query,
                    );
                    if !is_intrinsic(&value, Builtin::Number) {
                        return TypeView::Unknown;
                    }
                }
            }
        }
        self.intrinsic_instance(Builtin::Number)
    }

    pub(super) fn identifier_expression_type(
        &self,
        identifier: IdentifierReference,
        substitution: &Substitution,
        query: &TypeQuery<'ast>,
    ) -> TypeView {
        if self
            .binder
            .reference_of(identifier.node_id())
            .is_some_and(|id| self.is_builtin_undefined(id))
        {
            return TypeView::Nullish;
        }
        self.identifier_symbol(identifier).map_or_else(
            || {
                self.builtin_identifier(identifier)
                    .map_or(TypeView::Unknown, Self::builtin_value)
            },
            |symbol| self.reference_type(identifier, symbol, substitution, query),
        )
    }

    fn alternative_expression_types(
        &self,
        expression: Expr,
        this_owner: Option<Owner>,
        substitution: &Substitution,
        query: &TypeQuery<'ast>,
    ) -> TypeView {
        let mut pending = vec![expression];
        let mut results = Vec::new();
        while let Some(expression) = pending.pop() {
            if !query.spend() {
                return TypeView::Unknown;
            }
            match self.ast.expr_data(inner_expression(self.ast, expression)) {
                ExprData::LogicalExpression(logical)
                    if matches!(
                        logical.operator(self.ast),
                        ast::LogicalOperator::Or | ast::LogicalOperator::NullishCoalescing
                    ) =>
                {
                    pending.push(logical.right(self.ast));
                    pending.push(logical.left(self.ast));
                }
                ExprData::AssignmentExpression(assignment)
                    if assignment.operator(self.ast) == ast::AssignmentOperator::Assign =>
                {
                    pending.push(assignment.right(self.ast));
                }
                ExprData::AssignmentExpression(assignment)
                    if matches!(
                        assignment.operator(self.ast),
                        ast::AssignmentOperator::LogicalOrAssign
                            | ast::AssignmentOperator::NullishAssign
                    ) =>
                {
                    let Some(left) = super::ast_helpers::assignment_target_expression(
                        self.ast,
                        assignment.left(self.ast),
                    ) else {
                        return TypeView::Unknown;
                    };
                    pending.push(assignment.right(self.ast));
                    pending.push(left);
                }
                _ => {
                    let value = self.expression_type_with_substitution(
                        expression,
                        this_owner,
                        substitution,
                        query,
                    );
                    if matches!(value, TypeView::Unknown) {
                        return TypeView::Unknown;
                    }
                    results.push(value);
                }
            }
        }
        combine_result_types(results)
    }

    pub(super) fn identifier_symbol(
        &self,
        identifier: IdentifierReference,
    ) -> Option<ast::SymbolId> {
        let reference = self.binder.reference_of(identifier.node_id())?;
        self.binder.reference(reference).resolution().symbol()
    }

    pub(super) fn member_expression_type(
        &self,
        member: MemberExpression,
        this_owner: Option<Owner>,
        substitution: &Substitution,
        query: &TypeQuery<'ast>,
    ) -> TypeView {
        self.resolve_member_path(member, this_owner, substitution, query, None, |_, _| {})
            .map_or(TypeView::Unknown, |member| member.value)
    }

    pub(super) fn resolve_member_path(
        &self,
        mut member: MemberExpression,
        this_owner: Option<Owner>,
        substitution: &Substitution,
        query: &TypeQuery<'ast>,
        narrowed_root: Option<&TypeView>,
        mut visit: impl FnMut(IdentifierName, &MemberResolution),
    ) -> Option<MemberResolution> {
        let last = self.member_step(member)?;
        let mut prefixes = Vec::new();
        let root = loop {
            let object = inner_expression(self.ast, member.object(self.ast));
            let ExprData::MemberExpression(prefix) = self.ast.expr_data(object) else {
                break object;
            };
            prefixes.push(self.member_step(prefix)?);
            member = prefix;
        };
        let mut receiver = match narrowed_root {
            Some(value) => Cow::Borrowed(value),
            None => Cow::Owned(self.expression_type_with_substitution(
                root,
                this_owner,
                substitution,
                query,
            )),
        };
        let mut resolve_segment = |receiver: &TypeView, step: MemberStep| match step {
            MemberStep::Named(identifier) => {
                let name = self.ast.get_utf8(identifier.name(self.ast));
                let member = self.lookup_member(receiver, name, this_owner, query)?;
                visit(identifier, &member);
                Some(member)
            }
            MemberStep::Computed(index) => {
                let index =
                    self.expression_type_with_substitution(index, this_owner, substitution, query);
                let value = if is_intrinsic(&index, Builtin::Number) {
                    self.sequence_element(receiver, query)?
                } else {
                    self.keyed_member_value(receiver, &index, this_owner, query)?
                };
                Some(MemberResolution { fact: None, value })
            }
            MemberStep::TupleIndex(index) => Some(MemberResolution {
                fact: None,
                value: self.indexed_element(receiver, index, query)?,
            }),
        };
        for identifier in prefixes.into_iter().rev() {
            receiver = Cow::Owned(resolve_segment(&receiver, identifier)?.value);
        }
        resolve_segment(&receiver, last)
    }

    pub(super) fn this_expression_type(
        this_owner: Option<Owner>,
        substitution: &Substitution,
    ) -> TypeView {
        this_owner.map_or(TypeView::Unknown, |owner| {
            TypeView::from_summary(
                TypeSummary {
                    has_properties: true,
                    owner: Some(owner),
                    ..TypeSummary::default()
                },
                Cow::Borrowed(substitution),
            )
        })
    }

    pub(super) fn super_expression_type(
        &self,
        this_owner: Option<Owner>,
        substitution: &Substitution,
        query: &TypeQuery<'ast>,
    ) -> TypeView {
        this_owner.map_or(TypeView::Unknown, |owner| {
            self.super_type(owner, substitution, query)
        })
    }

    pub(super) fn arrow_expression_type(
        &self,
        function: ArrowFunctionExpression,
        this_owner: Option<Owner>,
        substitution: &Substitution,
        query: &TypeQuery<'ast>,
    ) -> TypeView {
        let result = function
            .return_type(self.ast)
            .map(|annotation| ResultSource::Type(annotation.type_annotation(self.ast)))
            .or_else(|| {
                if function.r#async(self.ast) {
                    return None;
                }
                let body = function.body(self.ast);
                body.as_expr(self.ast)
                    .map(ResultSource::Expr)
                    .or_else(|| body.as_function_body(self.ast).map(ResultSource::Body))
            });
        self.callable_type(result, this_owner, substitution, query)
    }

    pub(super) fn function_expression_type(
        &self,
        function: Function,
        this_owner: Option<Owner>,
        substitution: &Substitution,
        query: &TypeQuery<'ast>,
    ) -> TypeView {
        let result = function_result_source(self.ast, function);
        self.callable_type(result, this_owner, substitution, query)
    }

    pub(super) fn class_expression_type(
        &self,
        class: Class,
        substitution: &Substitution,
        query: &TypeQuery<'ast>,
    ) -> TypeView {
        let declared_symbol = class
            .id(self.ast)
            .and_then(|identifier| self.binder.symbol_of(identifier.node_id()));
        let contextual_symbol = self
            .types
            .class_expression_owners
            .get(&span_key(class.span(self.ast)))
            .copied();
        let symbol = declared_symbol.or(contextual_symbol);
        if let Some(symbol) = declared_symbol {
            return self.value_space_view(symbol, &[], substitution, query);
        }
        TypeView::from_summary(
            TypeSummary {
                owner: symbol.map(|symbol| Owner::symbol(symbol, OwnerSide::Static)),
                ..TypeSummary::CLASS
            },
            Cow::Borrowed(substitution),
        )
    }

    pub(super) fn object_expression_type(
        &self,
        object: ObjectExpression,
        substitution: &Substitution,
    ) -> TypeView {
        let owner = self
            .types
            .object_literal_owners
            .get(&span_key(object.span(self.ast)))
            .copied()
            .map(|shape| Owner::anonymous(shape, OwnerSide::Object));
        TypeView::from_summary(
            TypeSummary {
                has_properties: !object.properties(self.ast).is_empty(),
                owner,
                ..TypeSummary::default()
            },
            Cow::Borrowed(substitution),
        )
    }

    pub(super) fn conditional_expression_type(
        &self,
        conditional: ConditionalExpression,
        this_owner: Option<Owner>,
        substitution: &Substitution,
        query: &TypeQuery<'ast>,
    ) -> TypeView {
        let consequent = self.expression_type_with_substitution(
            conditional.consequent(self.ast),
            this_owner,
            substitution,
            query,
        );
        let alternate = self.expression_type_with_substitution(
            conditional.alternate(self.ast),
            this_owner,
            substitution,
            query,
        );
        combine_result_types(vec![consequent, alternate])
    }

    pub(super) fn sequence_expression_type(
        &self,
        sequence: SequenceExpression,
        this_owner: Option<Owner>,
        substitution: &Substitution,
        query: &TypeQuery<'ast>,
    ) -> TypeView {
        let Some(last) = sequence
            .expressions(self.ast)
            .last()
            .map(|index| self.ast.get_node_in_sub_range(index))
        else {
            return TypeView::Unknown;
        };
        self.expression_type_with_substitution(last, this_owner, substitution, query)
    }

    pub(super) fn super_type(
        &self,
        owner: Owner,
        substitution: &Substitution,
        query: &TypeQuery<'ast>,
    ) -> TypeView {
        self.types
            .bases
            .get(&owner)
            .and_then(|bases| bases.first())
            .map_or(TypeView::Unknown, |base| {
                self.resolve_base(*base, substitution, query)
            })
    }
}

fn numeric_binary(operator: ast::BinaryOperator) -> bool {
    matches!(
        operator,
        ast::BinaryOperator::Add
            | ast::BinaryOperator::Subtract
            | ast::BinaryOperator::Multiply
            | ast::BinaryOperator::Divide
            | ast::BinaryOperator::Modulo
            | ast::BinaryOperator::Exponent
            | ast::BinaryOperator::BitwiseOr
            | ast::BinaryOperator::BitwiseAnd
            | ast::BinaryOperator::BitwiseXor
            | ast::BinaryOperator::LeftShift
            | ast::BinaryOperator::RightShift
            | ast::BinaryOperator::UnsignedRightShift
    )
}

fn is_intrinsic(value: &TypeView, builtin: Builtin) -> bool {
    match value {
        TypeView::Atomic(atomic) => atomic.owner.as_ref().is_some_and(|owner| {
            owner.owner.side == OwnerSide::Instance
                && owner.owner.identity == super::super::type_view::OwnerIdentity::Builtin(builtin)
        }),
        TypeView::Constrained(value) => is_intrinsic(value, builtin),
        TypeView::Union(types) => {
            !types.is_empty() && types.iter().all(|value| is_intrinsic(value, builtin))
        }
        _ => false,
    }
}
