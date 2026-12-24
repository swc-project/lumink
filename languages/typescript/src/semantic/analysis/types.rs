//! Resolve type annotations, qualified names, and generic substitutions.

use super::state::{AliasTarget, MemberResolution, ResultSource, TypeSource};

use super::super::builtins::Builtin;
use super::super::type_view::{
    ElementSource, Owner, OwnerSide, Substitution, TupleSource, TypeSummary, TypeView,
};
use super::Analysis;
use super::ast_helpers::{inner_expression, nodes, span_key};
use super::query::{ALIAS_EXPANSION_WORK, COMPOSITE_TYPE_WORK, QueryKey, TypeQuery};
use std::borrow::Cow;
use swc_next_ecma_ast::{
    self as ast, Ast, Expr, ExprData, GetSpan, IdentifierName, SubRange, TsQualifiedName,
    TsQualifiedNameLeftData, TsType, TsTypeData, TsTypeElement, TsTypeElementData, TsTypeName,
    TsTypeNameData, TsTypeQueryExprNameData,
};
use swc_next_ecma_semantic::{ReferenceSpace, SymbolFlags};

impl<'semantic, 'ast> Analysis<'semantic, 'ast> {
    pub(super) fn resolve_type_arguments(
        &self,
        arguments: Option<ast::TsTypeParameterInstantiation>,
        substitution: &Substitution,
        query: &TypeQuery<'ast>,
    ) -> Vec<TypeView> {
        arguments.map_or_else(Vec::new, |arguments| {
            nodes(self.ast, arguments.params(self.ast))
                .map(|ty| self.type_view_from_type(ty, substitution, query))
                .collect()
        })
    }

    pub(super) fn type_view_from_type(
        &self,
        mut ty: TsType,
        substitution: &Substitution,
        query: &TypeQuery<'ast>,
    ) -> TypeView {
        if !query.spend() {
            return TypeView::Unknown;
        }
        let mut readonly = false;
        loop {
            ty = match self.ast.ts_type_data(ty) {
                TsTypeData::TsParenthesizedType(parenthesized) => {
                    parenthesized.type_annotation(self.ast)
                }
                TsTypeData::TsTypeOperator(operator)
                    if operator.operator(self.ast) == ast::TsTypeOperatorKind::Readonly =>
                {
                    readonly = true;
                    operator.type_annotation(self.ast)
                }
                _ => break,
            };
        }
        match self.ast.ts_type_data(ty) {
            TsTypeData::TsNullKeyword(_) | TsTypeData::TsUndefinedKeyword(_) => TypeView::Nullish,
            TsTypeData::TsStringKeyword(_) | TsTypeData::TsTemplateLiteralType(_) => {
                self.intrinsic_instance(Builtin::String)
            }
            TsTypeData::TsNumberKeyword(_) => self.intrinsic_instance(Builtin::Number),
            TsTypeData::TsBigIntKeyword(_) => self.intrinsic_instance(Builtin::BigInt),
            TsTypeData::TsSymbolKeyword(_) => self.intrinsic_instance(Builtin::Symbol),
            TsTypeData::TsLiteralType(literal) => match self
                .ast
                .ts_literal_data(literal.literal(self.ast))
            {
                ast::TsLiteralData::StringLiteral(literal) => self.string_literal_type(literal),
                ast::TsLiteralData::TemplateLiteral(_) => self.intrinsic_instance(Builtin::String),
                ast::TsLiteralData::NumericLiteral(_) => self.intrinsic_instance(Builtin::Number),
                ast::TsLiteralData::BigIntLiteral(_) => self.intrinsic_instance(Builtin::BigInt),
                _ => TypeView::Unknown,
            },
            TsTypeData::TsArrayType(array) => TypeView::Array {
                element: Some(ElementSource::Annotation(array.element_type(self.ast))),
                substitution: query.clone_substitution(substitution),
                readonly,
            },
            TsTypeData::TsMappedType(mapped) => {
                TypeView::Mapped(mapped, query.clone_substitution(substitution))
            }
            TsTypeData::TsIndexedAccessType(indexed) => {
                self.indexed_access_type(indexed, substitution, query)
            }
            TsTypeData::TsTupleType(tuple) => TypeView::Tuple {
                source: TupleSource::Annotation(tuple),
                substitution: query.clone_substitution(substitution),
                readonly,
            },
            TsTypeData::TsFunctionType(function) => {
                let result = self.type_view_from_result_source(
                    ResultSource::Type(function.return_type(self.ast).type_annotation(self.ast)),
                    None,
                    substitution,
                    query,
                );
                TypeView::from_summary(TypeSummary::FUNCTION, Cow::Borrowed(substitution))
                    .with_call_result(result)
            }
            TsTypeData::TsConstructorType(constructor) => {
                let result = self.type_view_from_result_source(
                    ResultSource::Type(constructor.return_type(self.ast).type_annotation(self.ast)),
                    None,
                    substitution,
                    query,
                );
                TypeView::from_summary(TypeSummary::CLASS, Cow::Borrowed(substitution))
                    .with_construct_result(result)
            }
            TsTypeData::TsUnionType(union) => combine_result_types(
                nodes(self.ast, union.types(self.ast))
                    .map(|ty| self.type_view_from_type(ty, substitution, query))
                    .collect(),
            ),
            TsTypeData::TsIntersectionType(intersection) => TypeView::Intersection(
                nodes(self.ast, intersection.types(self.ast))
                    .map(|ty| self.type_view_from_type(ty, substitution, query))
                    .collect(),
            ),
            TsTypeData::TsTypeLiteral(literal) => self
                .types
                .type_literal_owners
                .get(&span_key(literal.span(self.ast)))
                .copied()
                .map_or_else(
                    || {
                        self.type_view_from_signatures(
                            literal.members(self.ast),
                            summary_from_signatures(self.ast, literal.members(self.ast)),
                            substitution,
                            query,
                        )
                    },
                    |anonymous| {
                        let mut shape =
                            summary_from_signatures(self.ast, literal.members(self.ast));
                        shape.owner = Some(Owner::anonymous(anonymous, OwnerSide::Instance));
                        self.type_view_from_signatures(
                            literal.members(self.ast),
                            shape,
                            substitution,
                            query,
                        )
                    },
                ),
            TsTypeData::TsTypeQuery(type_query) => {
                if !query.spend_units(COMPOSITE_TYPE_WORK) {
                    return TypeView::Unknown;
                }
                self.type_query_view(type_query, substitution, query)
            }
            TsTypeData::TsTypeReference(reference) => {
                let Some(symbol) = self.symbol_from_type_name(reference.type_name(self.ast)) else {
                    return self
                        .builtin_type_name(reference.type_name(self.ast))
                        .map_or(TypeView::Unknown, |builtin| {
                            self.builtin_type_reference(builtin, reference, substitution, query)
                        });
                };
                let arguments = self.resolve_type_arguments(
                    reference.type_arguments(self.ast),
                    substitution,
                    query,
                );
                self.type_space_view(symbol, &arguments, substitution, query)
            }
            _ => TypeView::Unknown,
        }
    }

    pub(super) fn type_view_from_signatures(
        &self,
        signatures: SubRange<TsTypeElement>,
        shape: TypeSummary,
        substitution: &Substitution,
        query: &TypeQuery<'ast>,
    ) -> TypeView {
        let mut view = TypeView::from_summary(shape, Cow::Borrowed(substitution));
        for signature in nodes(self.ast, signatures) {
            match self.ast.ts_type_element_data(signature) {
                TsTypeElementData::TsCallSignatureDeclaration(signature) => {
                    let Some(annotation) = &signature.return_type(self.ast) else {
                        continue;
                    };
                    let result = self.type_view_from_result_source(
                        ResultSource::Type(annotation.type_annotation(self.ast)),
                        None,
                        substitution,
                        query,
                    );
                    view = view.with_call_result(result);
                }
                TsTypeElementData::TsConstructSignatureDeclaration(signature) => {
                    let Some(annotation) = &signature.return_type(self.ast) else {
                        continue;
                    };
                    let result = self.type_view_from_result_source(
                        ResultSource::Type(annotation.type_annotation(self.ast)),
                        None,
                        substitution,
                        query,
                    );
                    view = view.with_construct_result(result);
                }
                _ => {}
            }
        }
        view
    }

    pub(super) fn entity_substitution<'outer>(
        &self,
        symbol: ast::SymbolId,
        arguments: &[TypeView],
        outer: &'outer Substitution,
        query: &TypeQuery<'ast>,
    ) -> Cow<'outer, Substitution> {
        let Some(parameters) = self.types.type_parameters.get(symbol) else {
            return Cow::Borrowed(outer);
        };
        // Local values and aliases still refer to their enclosing generic
        // parameters. Bind this entity's parameters on top of that environment.
        let mut bindings: Substitution = outer
            .iter()
            .map(|(parameter, value)| (*parameter, query.clone_view(value)))
            .collect();
        bindings.extend(parameters.iter().enumerate().map(|(index, parameter)| {
            let value = arguments
                .get(index)
                .map(|value| query.clone_view(value))
                .or_else(|| substituted_type(outer, *parameter, query))
                .unwrap_or_else(|| {
                    self.resolve_type_parameter_constraint(*parameter, outer, query)
                });
            (*parameter, value)
        }));
        Cow::Owned(bindings)
    }

    pub(super) fn resolve_type_parameter_constraint(
        &self,
        parameter: ast::SymbolId,
        substitution: &Substitution,
        query: &TypeQuery<'ast>,
    ) -> TypeView {
        let Some(&constraint) = self.types.type_parameter_constraints.get(parameter) else {
            return TypeView::Unknown;
        };
        let Some(_active) = query.enter(QueryKey::Constraint(parameter)) else {
            return TypeView::Unknown;
        };
        self.type_view_from_type(constraint, substitution, query)
    }

    pub(super) fn value_space_view(
        &self,
        mut symbol: ast::SymbolId,
        arguments: &[TypeView],
        substitution: &Substitution,
        query: &TypeQuery<'ast>,
    ) -> TypeView {
        if arguments.is_empty()
            && substitution.is_empty()
            && let Some(&target) = self
                .types
                .value_aliases
                .as_ref()
                .and_then(|aliases| aliases.get(symbol))
        {
            match target {
                AliasTarget::Symbol(target) => symbol = target,
                AliasTarget::Cycle => return TypeView::Unknown,
            }
        }
        if let Some(value) = substituted_type(substitution, symbol, query) {
            return value;
        }
        if let Some(target) = self.binder.ts_import_alias_target(symbol) {
            return self.value_space_view(target, arguments, substitution, query);
        }
        let Some(_active) = query.enter(QueryKey::Value(symbol)) else {
            return TypeView::Unknown;
        };
        let entity_substitution = self.entity_substitution(symbol, arguments, substitution, query);
        let mut value = if let Some(source) = self.types.value_sources.get(symbol).copied() {
            if !substitution.is_empty()
                && self.simple_value_alias(symbol).is_some()
                && !query.spend_units(ALIAS_EXPANSION_WORK)
            {
                return TypeView::Unknown;
            }
            self.type_view_from_source(source, &entity_substitution, query)
        } else {
            query.observes_summary();
            let shape = self
                .types
                .summaries
                .get(symbol)
                .copied()
                .unwrap_or_else(|| {
                    summary_from_symbol_flags(symbol, self.binder.symbol(symbol).flags)
                });
            TypeView::from_summary(shape, Cow::Borrowed(&entity_substitution))
        };
        if let Some(result) = self.types.function_results.get(symbol).copied() {
            let result =
                self.type_view_from_result_source(result, None, &entity_substitution, query);
            value = value.with_call_result(result);
        }
        value
    }

    pub(super) fn type_space_view(
        &self,
        mut symbol: ast::SymbolId,
        arguments: &[TypeView],
        substitution: &Substitution,
        query: &TypeQuery<'ast>,
    ) -> TypeView {
        if arguments.is_empty()
            && substitution.is_empty()
            && let Some(&target) = self
                .types
                .type_aliases
                .as_ref()
                .and_then(|aliases| aliases.get(symbol))
        {
            match target {
                AliasTarget::Symbol(target) => symbol = target,
                AliasTarget::Cycle => return TypeView::Unknown,
            }
        }
        if let Some(value) = substituted_type(substitution, symbol, query) {
            return value;
        }
        let Some(symbol) = self.symbol_in_space(symbol, ReferenceSpace::Type) else {
            return TypeView::Unknown;
        };
        let flags = self.binder.symbol(symbol).flags & SymbolFlags::TYPE_SPACE;
        if flags.contains(SymbolFlags::TYPE_PARAMETER) {
            return TypeView::Constrained(Box::new(self.resolve_type_parameter_constraint(
                symbol,
                substitution,
                query,
            )));
        }
        let Some(_active) = query.enter(QueryKey::Type(symbol)) else {
            return TypeView::Unknown;
        };
        let entity_substitution = self.entity_substitution(symbol, arguments, substitution, query);
        if flags.contains(SymbolFlags::TYPE_ALIAS)
            && let Some(source) = self.types.type_sources.get(symbol).copied()
        {
            if !query.spend_units(ALIAS_EXPANSION_WORK) {
                return TypeView::Unknown;
            }
            return self.type_view_from_source(source, &entity_substitution, query);
        }
        if flags.contains(SymbolFlags::INTERFACE)
            && !flags.contains(SymbolFlags::CLASS)
            && let Some(TypeSource::Signatures(signatures)) =
                self.types.type_sources.get(symbol).copied()
        {
            let mut shape = summary_from_signatures(self.ast, signatures);
            shape.owner = Some(Owner::symbol(symbol, OwnerSide::Instance));
            return self.type_view_from_signatures(signatures, shape, &entity_substitution, query);
        }
        let mut shape = summary_from_symbol_flags(symbol, flags);
        shape.constructable = false;
        if flags.contains(SymbolFlags::CLASS) && !flags.contains(SymbolFlags::INTERFACE) {
            shape.has_properties = self.types.classes_with_instance_members.contains(&symbol);
        }
        if let Some(owner) = &mut shape.owner
            && owner.side == OwnerSide::Static
        {
            owner.side = OwnerSide::Instance;
        }
        TypeView::from_summary(shape, Cow::Owned(entity_substitution.into_owned()))
    }

    pub(super) fn type_view_from_source(
        &self,
        source: TypeSource,
        substitution: &Substitution,
        query: &TypeQuery<'ast>,
    ) -> TypeView {
        match source {
            TypeSource::Expr(expression) => {
                self.expression_type_with_substitution(expression, None, substitution, query)
            }
            TypeSource::This(owner) => {
                query.observes_summary();
                Self::this_expression_type(self.resolved_this_owner(Some(owner)), substitution)
            }
            TypeSource::Type(ty) => self.type_view_from_type(ty, substitution, query),
            TypeSource::ContextualType(ty, index) => self.contextual_type(ty, index, query),
            TypeSource::Projection(index) => self.projection_type(index, substitution, query),
            TypeSource::Signatures(signatures) => self.type_view_from_signatures(
                signatures,
                summary_from_signatures(self.ast, signatures),
                substitution,
                query,
            ),
        }
    }

    pub(super) fn symbol_from_type_name(&self, name: TsTypeName) -> Option<ast::SymbolId> {
        match self.ast.ts_type_name_data(name) {
            TsTypeNameData::IdentifierReference(identifier) => self.identifier_symbol(identifier),
            TsTypeNameData::TsQualifiedName(name) => {
                self.resolve_qualified_type_name(name, |_, _, _| {})
            }
        }
    }

    pub(super) fn qualified_name_parts(
        &self,
        name: TsQualifiedName,
    ) -> (ast::TsQualifiedNameLeft, Vec<IdentifierName>) {
        let mut left = name.left(self.ast);
        let mut prefixes = Vec::new();
        while let TsQualifiedNameLeftData::TsQualifiedName(prefix) =
            self.ast.ts_qualified_name_left_data(left)
        {
            prefixes.push(prefix.right(self.ast));
            left = prefix.left(self.ast);
        }
        (left, prefixes)
    }

    pub(super) fn resolve_qualified_type_name(
        &self,
        name: TsQualifiedName,
        mut visit: impl FnMut(IdentifierName, ReferenceSpace, Option<ast::SymbolId>),
    ) -> Option<ast::SymbolId> {
        let (left, prefixes) = self.qualified_name_parts(name);
        let mut owner = match self.ast.ts_qualified_name_left_data(left) {
            TsQualifiedNameLeftData::IdentifierReference(identifier) => {
                self.identifier_symbol(identifier)
            }
            _ => None,
        };
        for prefix in prefixes.into_iter().rev() {
            owner = owner.and_then(|symbol| {
                self.qualified_type_member(symbol, prefix, ReferenceSpace::Namespace)
            });
            visit(prefix, ReferenceSpace::Namespace, owner);
        }
        let last = name.right(self.ast);
        let symbol =
            owner.and_then(|symbol| self.qualified_type_member(symbol, last, ReferenceSpace::Type));
        visit(last, ReferenceSpace::Type, symbol);
        symbol
    }

    pub(super) fn qualified_type_member(
        &self,
        owner: ast::SymbolId,
        name: IdentifierName,
        space: ReferenceSpace,
    ) -> Option<ast::SymbolId> {
        let owner = self.binder.ts_import_alias_target(owner).unwrap_or(owner);
        let name = self.ast.get_utf8(name.name(self.ast)).as_bytes();
        let member = self
            .binder
            .ts_namespace_member(owner, name)
            .or_else(|| self.binder.ts_enum_member(owner, name))
            .or_else(|| {
                self.binder
                    .binding(*self.types.ambient_scopes.get(&owner)?, name)
            })?;
        self.symbol_in_space(member, space)
    }

    pub(super) fn symbol_in_space(
        &self,
        symbol: ast::SymbolId,
        space: ReferenceSpace,
    ) -> Option<ast::SymbolId> {
        let wanted = if space == ReferenceSpace::Type {
            SymbolFlags::TYPE_SPACE
        } else {
            SymbolFlags::NAMESPACE_SPACE
        };
        if self.binder.symbol(symbol).flags.intersects(wanted) {
            return Some(symbol);
        }
        self.binder
            .ts_import_alias_target(symbol)
            .filter(|&target| self.binder.symbol(target).flags.intersects(wanted))
    }

    pub(super) fn type_query_view(
        &self,
        type_query: ast::TsTypeQuery,
        substitution: &Substitution,
        query: &TypeQuery<'ast>,
    ) -> TypeView {
        query.observes_summary();
        let owner = self.resolved_this_owner(
            self.types
                .type_query_owners
                .get(&type_query.node_id())
                .copied(),
        );
        let name = match self
            .ast
            .ts_type_query_expr_name_data(type_query.expr_name(self.ast))
        {
            TsTypeQueryExprNameData::TsTypeName(name) => name,
            TsTypeQueryExprNameData::ThisExpression(_) => {
                return Self::this_expression_type(owner, substitution);
            }
            _ => return TypeView::Unknown,
        };
        match self.ast.ts_type_name_data(name) {
            TsTypeNameData::IdentifierReference(identifier) => {
                self.identifier_expression_type(identifier, substitution, query)
            }
            TsTypeNameData::TsQualifiedName(name) => self
                .resolve_qualified_value(name, owner, substitution, query, |_, _| {})
                .map_or(TypeView::Unknown, |member| member.value),
        }
    }

    pub(super) fn resolve_qualified_value(
        &self,
        name: TsQualifiedName,
        this_owner: Option<Owner>,
        substitution: &Substitution,
        query: &TypeQuery<'ast>,
        mut visit: impl FnMut(IdentifierName, &MemberResolution),
    ) -> Option<MemberResolution> {
        let (left, prefixes) = self.qualified_name_parts(name);
        let mut receiver = match self.ast.ts_qualified_name_left_data(left) {
            TsQualifiedNameLeftData::IdentifierReference(identifier) => {
                self.identifier_expression_type(identifier, substitution, query)
            }
            TsQualifiedNameLeftData::ThisExpression(_) => {
                Self::this_expression_type(this_owner, substitution)
            }
            _ => return None,
        };
        // Advancing along the source path does not deepen shape evaluation.
        let mut resolve_segment = |receiver: &TypeView, identifier: IdentifierName| {
            let member_name = self.ast.get_utf8(identifier.name(self.ast));
            let member = self.lookup_member(receiver, member_name, this_owner, query)?;
            visit(identifier, &member);
            Some(member)
        };
        for identifier in prefixes.into_iter().rev() {
            receiver = resolve_segment(&receiver, identifier)?.value;
        }
        resolve_segment(&receiver, name.right(self.ast))
    }

    pub(super) fn symbol_from_expression(
        &self,
        expression: Expr,
        substitution: &Substitution,
        query: &TypeQuery<'ast>,
    ) -> Option<ast::SymbolId> {
        match self.ast.expr_data(inner_expression(self.ast, expression)) {
            ExprData::IdentifierReference(identifier) => self
                .binder
                .reference_of(identifier.node_id())
                .and_then(|reference| self.binder.reference(reference).resolution().symbol()),
            ExprData::MemberExpression(member) => {
                let object = self.expression_type_with_substitution(
                    member.object(self.ast),
                    None,
                    substitution,
                    query,
                );
                if member.computed(self.ast) {
                    return None;
                }
                let property = member.property(self.ast).as_identifier_name(self.ast)?;
                let name = self.ast.get_utf8(property.name(self.ast));
                self.lookup_member(&object, name, None, query)?.fact?.symbol
            }
            _ => None,
        }
    }

    pub(super) fn expression_summary(
        &self,
        expression: Expr,
        this_owner: Option<Owner>,
    ) -> TypeSummary {
        self.type_summary(&self.expression_type(expression, this_owner))
    }

    pub(super) fn annotation_summary(&self, ty: TsType) -> TypeSummary {
        self.type_summary(&self.type_view_from_type(ty, &Vec::new(), &TypeQuery::new()))
    }
}

pub(super) fn substituted_type(
    substitution: &Substitution,
    symbol: ast::SymbolId,
    query: &TypeQuery<'_>,
) -> Option<TypeView> {
    substitution
        .iter()
        .rev()
        .find_map(|(parameter, value)| (*parameter == symbol).then(|| query.clone_view(value)))
}

pub(super) fn type_view_contains_unknown(ty: &TypeView) -> bool {
    match ty {
        TypeView::Unknown => true,
        TypeView::Constrained(value) => type_view_contains_unknown(value),
        TypeView::Nullish | TypeView::PropertyKey(_) => false,
        TypeView::Tuple { substitution, .. }
        | TypeView::Array { substitution, .. }
        | TypeView::Mapped(_, substitution) => substitution
            .iter()
            .any(|(_, value)| type_view_contains_unknown(value)),
        TypeView::Atomic(atomic) => {
            let owner_is_unknown = atomic.owner.as_ref().is_some_and(|owner| {
                owner
                    .substitution
                    .iter()
                    .any(|(_, value)| type_view_contains_unknown(value))
            });
            owner_is_unknown
                || atomic.call_results.iter().any(type_view_contains_unknown)
                || atomic
                    .construct_results
                    .iter()
                    .any(type_view_contains_unknown)
        }
        TypeView::Union(types) | TypeView::Intersection(types) => {
            types.iter().any(type_view_contains_unknown)
        }
    }
}

pub(super) fn combine_result_types(mut results: Vec<TypeView>) -> TypeView {
    match results.len() {
        0 => TypeView::Unknown,
        1 => results.pop().unwrap_or(TypeView::Unknown),
        _ if results.iter().all(|ty| matches!(ty, TypeView::Nullish)) => TypeView::Nullish,
        _ => TypeView::Union(results),
    }
}

pub(super) fn refine_type(declared: TypeView, narrowed: TypeView) -> TypeView {
    match (&declared, &narrowed) {
        (_, TypeView::Unknown) => declared,
        (TypeView::Unknown, _) => narrowed,
        _ if declared == narrowed => declared,
        _ => TypeView::Intersection(vec![declared, narrowed]),
    }
}

pub(super) fn summary_from_symbol_flags(symbol: ast::SymbolId, flags: SymbolFlags) -> TypeSummary {
    if flags.contains(SymbolFlags::CLASS) {
        TypeSummary {
            owner: Some(Owner::symbol(symbol, OwnerSide::Static)),
            ..TypeSummary::CLASS
        }
    } else if flags.contains(SymbolFlags::FUNCTION) {
        let owner = (flags.contains(SymbolFlags::NAMESPACE_MODULE)
            || flags.contains(SymbolFlags::VALUE_MODULE))
        .then_some(Owner::symbol(symbol, OwnerSide::Namespace));
        TypeSummary {
            has_properties: owner.is_some(),
            owner,
            ..TypeSummary::FUNCTION
        }
    } else if flags.contains(SymbolFlags::NAMESPACE_MODULE)
        || flags.contains(SymbolFlags::VALUE_MODULE)
        || flags.intersects(SymbolFlags::REGULAR_ENUM | SymbolFlags::CONST_ENUM)
    {
        TypeSummary {
            has_properties: true,
            owner: Some(Owner::symbol(symbol, OwnerSide::Namespace)),
            ..TypeSummary::default()
        }
    } else if flags.contains(SymbolFlags::INTERFACE) {
        TypeSummary {
            has_properties: true,
            owner: Some(Owner::symbol(symbol, OwnerSide::Instance)),
            ..TypeSummary::default()
        }
    } else {
        TypeSummary::default()
    }
}

pub(super) fn summary_from_signatures(
    ast: &Ast<'_>,
    signatures: SubRange<TsTypeElement>,
) -> TypeSummary {
    let mut shape = TypeSummary::default();
    for signature in nodes(ast, signatures) {
        match ast.ts_type_element_data(signature) {
            TsTypeElementData::TsCallSignatureDeclaration(_) => shape.callable = true,
            TsTypeElementData::TsConstructSignatureDeclaration(_) => shape.constructable = true,
            TsTypeElementData::TsPropertySignature(_) | TsTypeElementData::TsMethodSignature(_) => {
                shape.has_properties = true;
            }
            TsTypeElementData::TsIndexSignature(_) => {}
        }
    }
    shape
}
