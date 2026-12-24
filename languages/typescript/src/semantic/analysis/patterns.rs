//! Classify assignment keys and resolve binding patterns through member queries.

use super::super::facts::{
    Occurrence, OccurrenceContext, OccurrenceProvenance, OccurrenceRole, SymbolKind,
    SymbolModifiers,
};
use super::super::occurrence_set::OccurrenceSet;
use super::super::type_view::TypeView;
use super::Analysis;
use super::ast_helpers::{nodes, static_name};
use super::projections::ProjectionStep;
use super::query::TypeQuery;
use super::state::{PendingPattern, PendingType, TypeSource};
use std::borrow::Cow;
use swc_next_ecma_ast::{self as ast, BindingPattern, BindingPatternData, GetSpan};

impl Analysis<'_, '_> {
    pub(super) fn collect_binding_pattern(
        &mut self,
        pattern: BindingPattern,
        source: Option<TypeSource>,
    ) {
        if !pattern.is_binding_identifier(self.ast)
            && let Some(source) = source
        {
            self.collect_pattern_type_sources(pattern, source);
            self.pending.patterns.push(PendingPattern {
                pattern,
                source,
                this_owner: self.this_owner(),
            });
        }
    }

    pub(super) fn collect_pattern_type_sources(
        &mut self,
        pattern: BindingPattern,
        source: TypeSource,
    ) {
        let ast = self.ast;
        let this_owner = self.this_owner();
        let mut pending = vec![(pattern, source)];
        while let Some((pattern, source)) = pending.pop() {
            match ast.binding_pattern_data(pattern) {
                BindingPatternData::BindingIdentifier(name) => {
                    if let Some(symbol) = self.binder.symbol_of(name.node_id()) {
                        self.types.value_sources.insert(symbol, source);
                        self.pending
                            .type_sources
                            .push(PendingType { symbol, source });
                    }
                }
                BindingPatternData::ObjectPattern(object) => {
                    for property in nodes(ast, object.properties(ast)) {
                        if property.computed(ast) {
                            continue;
                        }
                        let Some(Cow::Borrowed(name)) = static_name(ast, property.key(ast)) else {
                            continue;
                        };
                        let source = self.types.projections.add(
                            source,
                            ProjectionStep::Member(name),
                            this_owner,
                        );
                        pending.push((property.value(ast), source));
                    }
                }
                BindingPatternData::ArrayPattern(array) => {
                    for (index, slot) in array.elements(ast).iter().enumerate() {
                        if let Some(pattern) = ast.get_node_in_sub_range(slot) {
                            let source = self.types.projections.add(
                                source,
                                ProjectionStep::Index(index),
                                this_owner,
                            );
                            pending.push((pattern, source));
                        }
                    }
                }
                // A default or rest binding needs its own combined/projected shape.
                _ => {}
            }
        }
    }

    pub(super) fn collect_iteration_bindings(&mut self, statement: ast::ForOfStatement) {
        if statement.r#await(self.ast) {
            return;
        }
        let Some(declaration) = statement.left(self.ast).as_variable_declaration(self.ast) else {
            return;
        };
        let source = self.types.projections.add(
            self.local_value_source(statement.right(self.ast)),
            ProjectionStep::Element,
            self.this_owner(),
        );
        for binding in nodes(self.ast, declaration.declarators(self.ast)) {
            if binding.id(self.ast).is_binding_identifier(self.ast) {
                self.collect_pattern_type_sources(binding.id(self.ast), source);
            } else {
                self.collect_binding_pattern(binding.id(self.ast), Some(source));
            }
        }
    }

    pub(super) fn collect_assignment_pattern(&mut self, assignment: ast::AssignmentExpression) {
        let pattern = match self.ast.assignment_target_data(assignment.left(self.ast)) {
            ast::AssignmentTargetData::ObjectAssignmentTarget(pattern) => {
                BindingPattern::ObjectPattern(pattern)
            }
            ast::AssignmentTargetData::ArrayAssignmentTarget(pattern) => {
                BindingPattern::ArrayPattern(pattern)
            }
            _ => return,
        };
        // Assignment keys declare properties of the pattern itself, even
        // when the corresponding source property is missing or a method.
        let ast = self.ast;
        let mut pending = vec![pattern];
        while let Some(pattern) = pending.pop() {
            match ast.binding_pattern_data(pattern) {
                BindingPatternData::ObjectPattern(object) => {
                    for property in nodes(ast, object.properties(ast)) {
                        pending.push(property.value(ast));
                        self.collect_assignment_key(property);
                    }
                }
                BindingPatternData::ArrayPattern(array) => {
                    pending.extend(
                        array
                            .elements(ast)
                            .iter()
                            .filter_map(|slot| ast.get_node_in_sub_range(slot)),
                    );
                }
                BindingPatternData::AssignmentPattern(default) => pending.push(default.left(ast)),
                _ => {}
            }
        }
    }

    fn collect_assignment_key(&mut self, property: ast::BindingProperty) {
        if property.computed(self.ast) {
            return;
        }
        let Some(key) = property.key(self.ast).as_identifier_name(self.ast) else {
            return;
        };
        self.record_occurrence(
            70,
            Occurrence {
                span: key.span(self.ast).into(),
                symbol: None,
                kind: SymbolKind::Property,
                modifiers: SymbolModifiers::default(),
                role: OccurrenceRole::Declaration,
                context: OccurrenceContext::Pattern,
                provenance: OccurrenceProvenance::Syntax,
            },
        );
    }

    pub(super) fn resolve_pattern_members(&mut self, occurrences: &mut OccurrenceSet) {
        let ast = self.ast;
        for root in std::mem::take(&mut self.pending.patterns) {
            let source = match root.source {
                TypeSource::Expr(expression) => self.expression_type(expression, root.this_owner),
                source => self.type_view_from_source(source, &Vec::new(), &TypeQuery::new()),
            };
            // Visit each pattern node once, passing the resolved member value
            // downwards instead of reconstructing its path from every leaf.
            let mut pending = vec![(root.pattern, source)];
            while let Some((pattern, source)) = pending.pop() {
                match ast.binding_pattern_data(pattern) {
                    BindingPatternData::ObjectPattern(object) => {
                        for property in nodes(ast, object.properties(ast)) {
                            if let Some(value) =
                                self.resolve_pattern_property(property, &source, &root, occurrences)
                            {
                                pending.push((property.value(ast), value));
                            }
                        }
                    }
                    BindingPatternData::ArrayPattern(array) => {
                        for (index, slot) in array.elements(ast).iter().enumerate() {
                            if let Some(pattern) = ast.get_node_in_sub_range(slot)
                                && let Some(value) =
                                    self.indexed_element(&source, index, &TypeQuery::new())
                            {
                                pending.push((pattern, value));
                            }
                        }
                    }
                    BindingPatternData::AssignmentPattern(default) => {
                        pending.push((default.left(ast), source));
                    }
                    // Rest requires a new projected shape; the original object
                    // or tuple is not evidence for properties on that shape.
                    _ => {}
                }
            }
        }
    }

    fn resolve_pattern_property(
        &self,
        property: ast::BindingProperty,
        source: &TypeView,
        root: &PendingPattern,
        occurrences: &mut OccurrenceSet,
    ) -> Option<TypeView> {
        let ast = self.ast;
        let Cow::Borrowed(name) = static_name(ast, property.key(ast))? else {
            return None;
        };
        if property.computed(ast) && property.key(ast).as_identifier_name(ast).is_some() {
            return None;
        }
        // A fresh query for each edge keeps sibling count independent of the
        // work budget for resolving any one member's type.
        let member = self.lookup_member(source, name, root.this_owner, &TypeQuery::new())?;
        if !property.shorthand(ast)
            && !property.computed(ast)
            && let Some(key) = property.key(ast).as_identifier_name(ast)
            && let Some(fact) = member.fact
        {
            occurrences.resolve(
                70,
                Occurrence {
                    span: key.span(ast).into(),
                    symbol: fact.symbol.and_then(|id| self.symbol_ids.get(id).copied()),
                    kind: fact.kind,
                    modifiers: self.member_modifiers(fact, fact.kind),
                    role: OccurrenceRole::Reference,
                    context: OccurrenceContext::Pattern,
                    provenance: OccurrenceProvenance::TypeShape,
                },
            );
        }
        Some(member.value)
    }
}
