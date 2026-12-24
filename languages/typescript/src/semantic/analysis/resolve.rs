//! Resolve deferred uses after declaration collection has completed.

use super::state::{AliasTarget, ResolvedFacts, TypeSource};

use super::super::facts::{
    Occurrence, OccurrenceContext, OccurrenceProvenance, OccurrenceRole, SymbolKind,
    SymbolModifiers,
};
use super::super::occurrence_set::{Candidate, OccurrenceSet};
use super::super::symbol_table::SymbolTable;
use super::super::type_view::TypeSummary;
use super::Analysis;
use super::ast_helpers::{inner_expression, nodes};
use super::classify::{
    classify_type_summary, normalize_modifiers, reference_context, reference_kind, symbol_modifiers,
};
use super::declarations::owner_for_type_source;
use super::query::TypeQuery;
use super::types::{summary_from_signatures, summary_from_symbol_flags};
use swc_next_ecma_ast::{self as ast, TsTypeData, TsTypeNameData};
use swc_next_ecma_semantic::{ReferenceSpace, SymbolFlags};

impl<'semantic, 'ast> Analysis<'semantic, 'ast> {
    pub(super) fn finish(mut self) -> ResolvedFacts {
        let mut occurrences = OccurrenceSet::new(std::mem::take(&mut self.occurrence_candidates));
        self.resolve_ambient_imports(&mut occurrences);
        self.resolve_contextual_parameters();
        self.resolve_symbol_summaries(&mut occurrences);
        self.resolve_member_declarations(&mut occurrences);
        self.resolve_pattern_members(&mut occurrences);
        self.resolve_member_occurrences(&mut occurrences);
        self.resolve_pending_shorthands(&mut occurrences);
        let references = self.resolve_pending_references();
        self.into_resolved_facts(occurrences, references)
    }

    fn resolve_ambient_imports(&mut self, occurrences: &mut OccurrenceSet) {
        if self.pending.ambient_imports.is_empty() {
            return;
        }
        let ast = self.ast;
        let modules: std::collections::HashMap<_, _> = nodes(ast, ast.root_program().body(ast))
            .filter_map(|stmt| self.ambient_module_scope(stmt))
            .collect();
        for &(symbol, name, span) in &self.pending.ambient_imports {
            if let Some(&scope) = modules.get(name)
                && let Some(binding) = occurrences.get_mut(span.into())
            {
                binding.provenance = OccurrenceProvenance::Binding;
                self.types.ambient_scopes.insert(symbol, scope);
            }
        }
    }

    // A quoted ambient module has a scope but no namespace symbol. Its
    // bindings are public unless an export list or assignment says otherwise.
    fn ambient_module_scope(&self, stmt: ast::Stmt) -> Option<(&'ast str, ast::ScopeId)> {
        let ast = self.ast;
        let module = stmt.as_declaration(ast)?.as_ts_module_declaration(ast)?;
        let name = module.id(ast).as_string_literal(ast)?;
        let body = module.body(ast)?.as_ts_module_block(ast)?;
        if !module.declare(ast)
            || nodes(ast, body.body(ast)).any(|stmt| match ast.stmt_data(stmt) {
                ast::StmtData::ExportNamedDeclaration(export) => export.declaration(ast).is_none(),
                ast::StmtData::ExportAllDeclaration(_) | ast::StmtData::TsExportAssignment(_) => {
                    true
                }
                _ => false,
            })
        {
            return None;
        }
        Some((
            ast.get_wtf8(name.value(ast)).as_str()?,
            self.binder.scope_of(body.node_id())?,
        ))
    }

    pub(super) fn resolve_pending_shorthands(&mut self, occurrences: &mut OccurrenceSet) {
        for shorthand in std::mem::take(&mut self.pending.shorthands) {
            let reference = self.binder.reference(shorthand.reference_id);
            let symbol = reference.resolution().symbol();
            let shape = symbol
                .and_then(|symbol| self.types.summaries.get(symbol).copied())
                .unwrap_or_default();
            let kind = classify_type_summary(SymbolKind::Property, shape, false);
            let provenance = if kind == SymbolKind::Property {
                OccurrenceProvenance::Syntax
            } else {
                OccurrenceProvenance::TypeShape
            };
            occurrences.resolve(
                60,
                Occurrence {
                    span: shorthand.span.into(),
                    symbol: symbol.and_then(|symbol| self.symbol_ids.get(symbol).copied()),
                    kind,
                    role: OccurrenceRole::Declaration,
                    context: OccurrenceContext::Member,
                    provenance,
                    modifiers: SymbolModifiers::default(),
                },
            );
        }
    }

    pub(super) fn is_builtin_undefined(&self, reference_id: ast::ReferenceId) -> bool {
        let reference = self.binder.reference(reference_id);
        reference.flags.space == ReferenceSpace::Value
            && reference.resolution().symbol().is_none()
            && reference.resolution().candidate().is_none()
            && self.ast.get_utf8(reference.name) == "undefined"
    }

    pub(super) fn resolve_pending_references(&mut self) -> Vec<(u8, Occurrence)> {
        let pending_references = std::mem::take(&mut self.pending.references);
        let mut references = Vec::with_capacity(pending_references.len());
        for pending in pending_references {
            let reference = self.binder.reference(pending.reference_id);
            let Some(binding_symbol) = reference.resolution().symbol() else {
                let type_position = pending.space == ReferenceSpace::Type
                    && reference.resolution().candidate().is_none();
                let builtin = self.builtin_reference(pending.reference_id);
                let builtin_kind = builtin.and_then(|builtin| {
                    self.builtin_reference_kind(builtin, reference.flags.space, pending.called)
                });
                let (kind, provenance) = if let Some(kind) = builtin_kind {
                    (kind, OccurrenceProvenance::TypeShape)
                } else if type_position {
                    (SymbolKind::TypeAlias, OccurrenceProvenance::Syntax)
                } else if self.is_builtin_undefined(pending.reference_id) {
                    (SymbolKind::Variable, OccurrenceProvenance::BuiltinUndefined)
                } else {
                    (SymbolKind::Variable, OccurrenceProvenance::Unresolved)
                };
                references.push((
                    10,
                    Occurrence {
                        span: pending.span.into(),
                        symbol: None,
                        kind,
                        role: OccurrenceRole::Reference,
                        context: reference_context(pending.space),
                        provenance,
                        modifiers: if builtin_kind.is_some() {
                            SymbolModifiers::DEFAULT_LIBRARY
                        } else {
                            SymbolModifiers::default()
                        },
                    },
                ));
                continue;
            };
            let symbol = self.symbol_ids.get(binding_symbol).copied();
            let flags = self.binder.symbol(binding_symbol).flags;
            let type_position = reference.flags.space == ReferenceSpace::Type;
            let type_flags = if type_position {
                self.symbol_in_space(binding_symbol, ReferenceSpace::Type)
                    .map_or(SymbolFlags::empty(), |symbol| {
                        self.binder.symbol(symbol).flags & SymbolFlags::TYPE_SPACE
                    })
            } else {
                SymbolFlags::empty()
            };
            let base_kind = if type_position {
                reference_kind(type_flags, ReferenceSpace::Type)
            } else {
                self.reference_kind_overrides
                    .get(binding_symbol)
                    .copied()
                    .unwrap_or_else(|| reference_kind(flags, pending.space))
            };
            let mut kind = base_kind;
            if matches!(
                kind,
                SymbolKind::Variable | SymbolKind::Property | SymbolKind::Parameter
            ) && !pending.non_callable
                && let Some(shape) = self.types.summaries.get(binding_symbol).copied()
            {
                kind = classify_type_summary(kind, shape, pending.called);
            }
            let provenance = if flags.intersects(SymbolFlags::ANY_IMPORT)
                && self.binder.ts_import_alias_target(binding_symbol).is_none()
                && !self.types.ambient_scopes.contains_key(&binding_symbol)
            {
                OccurrenceProvenance::Unresolved
            } else if kind != base_kind {
                OccurrenceProvenance::TypeShape
            } else {
                OccurrenceProvenance::Binding
            };
            let modifiers = if type_position {
                symbol_modifiers(type_flags)
            } else {
                symbol.map_or_else(
                    || symbol_modifiers(flags),
                    |symbol| self.symbols[symbol.index()].modifiers,
                )
            };
            let modifiers = normalize_modifiers(kind, modifiers);
            let context = reference_context(pending.space);
            references.push((
                30,
                Occurrence {
                    span: pending.span.into(),
                    symbol,
                    kind,
                    role: OccurrenceRole::Reference,
                    context,
                    provenance,
                    modifiers,
                },
            ));
        }
        references
    }

    pub(super) fn into_resolved_facts(
        self,
        occurrences: OccurrenceSet,
        references: Vec<Candidate>,
    ) -> ResolvedFacts {
        ResolvedFacts {
            #[cfg(test)]
            symbols: self.symbols,
            #[cfg(test)]
            bindings: self.binding_symbols,
            occurrences: occurrences.finish(references),
        }
    }

    pub(super) fn resolve_symbol_summaries(&mut self, occurrences: &mut OccurrenceSet) {
        self.declarations_complete = true;
        self.types.value_aliases =
            Some(self.alias_targets(|symbol| self.simple_value_alias(symbol)));
        self.types.type_aliases = Some(self.alias_targets(|symbol| self.simple_type_alias(symbol)));
        for binding_symbol in self.binder.iter_symbols().map(|entry| entry.id) {
            let shape =
                summary_from_symbol_flags(binding_symbol, self.binder.symbol(binding_symbol).flags);
            if shape != TypeSummary::default() {
                self.types.summaries.insert(binding_symbol, shape);
            }
        }

        let pending_types = &self.pending.type_sources;
        let mut checkpoints = pending_types
            .iter()
            .map(|pending| self.types.summaries.get(pending.symbol).copied())
            .collect::<Vec<_>>();
        for _ in 0..=pending_types.len() {
            self.types.projections.reset_cache();
            #[cfg(test)]
            {
                self.summary_passes += 1;
            }
            for pending in pending_types {
                let mut shape = match pending.source {
                    TypeSource::Expr(expression) => self.expression_summary(expression, None),
                    TypeSource::This(owner) => self.type_summary(&Self::this_expression_type(
                        self.resolved_this_owner(Some(owner)),
                        &Vec::new(),
                    )),
                    TypeSource::Type(ty) => self.annotation_summary(ty),
                    TypeSource::ContextualType(ty, index) => {
                        self.type_summary(&self.contextual_type(ty, index, &TypeQuery::new()))
                    }
                    TypeSource::Projection(index) => self.type_summary(&self.projection_type(
                        index,
                        &Vec::new(),
                        &TypeQuery::new(),
                    )),
                    TypeSource::Signatures(signatures) => {
                        summary_from_signatures(self.ast, signatures)
                    }
                };
                if shape.owner.is_none() {
                    shape.owner = owner_for_type_source(self.ast, pending.symbol, pending.source);
                }
                let flags = self.binder.symbol(pending.symbol).flags;
                let value_shape = summary_from_symbol_flags(pending.symbol, flags);
                if flags.contains(SymbolFlags::CLASS)
                    || flags.contains(SymbolFlags::FUNCTION)
                    || flags.intersects(SymbolFlags::REGULAR_ENUM | SymbolFlags::CONST_ENUM)
                    || flags.contains(SymbolFlags::NAMESPACE_MODULE)
                    || flags.contains(SymbolFlags::VALUE_MODULE)
                {
                    shape.callable |= value_shape.callable;
                    shape.constructable |= value_shape.constructable;
                    shape.has_properties |= value_shape.has_properties;
                    shape.owner = value_shape.owner.or(shape.owner);
                }
                self.types.summaries.insert(pending.symbol, shape);
            }
            // Redeclarations can overwrite a symbol several times in one pass.
            // Only changes to the persistent end state require another pass.
            let mut changed = false;
            for (pending, checkpoint) in pending_types.iter().zip(&mut checkpoints) {
                let current = self.types.summaries.get(pending.symbol).copied();
                changed |= *checkpoint != current;
                *checkpoint = current;
            }
            if !changed {
                break;
            }
        }

        for occurrence in occurrences.iter_mut() {
            let Some(symbol) = occurrence.symbol else {
                continue;
            };
            // An unresolved import target cannot inherit the shape of a local
            // declaration that happens to share its binder symbol.
            if !matches!(
                occurrence.provenance,
                OccurrenceProvenance::Binding | OccurrenceProvenance::TypeShape
            ) || !matches!(
                occurrence.kind,
                SymbolKind::Variable | SymbolKind::Property | SymbolKind::Parameter
            ) {
                continue;
            }
            let binding_symbol = self.binding_symbols[symbol.index()];
            let Some(shape) = self.types.summaries.get(binding_symbol).copied() else {
                continue;
            };
            let kind = classify_type_summary(occurrence.kind, shape, false);
            if kind != occurrence.kind {
                occurrence.provenance = OccurrenceProvenance::TypeShape;
            }
            occurrence.kind = kind;
            occurrence.modifiers = normalize_modifiers(kind, occurrence.modifiers);
            let symbol = &mut self.symbols[symbol.index()];
            symbol.kind = kind;
            symbol.modifiers = normalize_modifiers(kind, symbol.modifiers);
        }
    }

    pub(super) fn alias_targets(
        &self,
        forward: impl Fn(ast::SymbolId) -> Option<ast::SymbolId>,
    ) -> SymbolTable<AliasTarget> {
        let symbols = self.binder.iter_symbols();
        let mut targets = SymbolTable::new(symbols.count());
        let mut path = Vec::new();
        for entry in self.binder.iter_symbols() {
            let mut symbol = entry.id;
            let target = loop {
                if let Some(&target) = targets.get(symbol) {
                    break target;
                }
                let Some(next) = forward(symbol) else {
                    break AliasTarget::Symbol(symbol);
                };
                // A visit to this entry before the path is completed is a cycle.
                targets.insert(symbol, AliasTarget::Cycle);
                path.push(symbol);
                symbol = next;
            };
            for alias in path.drain(..) {
                targets.insert(alias, target);
            }
        }
        targets
    }

    pub(super) fn simple_value_alias(&self, symbol: ast::SymbolId) -> Option<ast::SymbolId> {
        if let Some(target) = self.binder.ts_import_alias_target(symbol) {
            return Some(target);
        }
        if self.types.type_parameters.get(symbol).is_some()
            || self.types.function_results.get(symbol).is_some()
        {
            return None;
        }
        let TypeSource::Expr(expression) = *self.types.value_sources.get(symbol)? else {
            return None;
        };
        let identifier =
            inner_expression(self.ast, expression).as_identifier_reference(self.ast)?;
        self.identifier_symbol(identifier)
    }

    pub(super) fn simple_type_alias(&self, symbol: ast::SymbolId) -> Option<ast::SymbolId> {
        if !self
            .binder
            .symbol(symbol)
            .flags
            .contains(SymbolFlags::TYPE_ALIAS)
            || self.types.type_parameters.get(symbol).is_some()
        {
            return None;
        }
        let TypeSource::Type(mut ty) = *self.types.type_sources.get(symbol)? else {
            return None;
        };
        while let TsTypeData::TsParenthesizedType(parenthesized) = self.ast.ts_type_data(ty) {
            ty = parenthesized.type_annotation(self.ast);
        }
        let TsTypeData::TsTypeReference(reference) = self.ast.ts_type_data(ty) else {
            return None;
        };
        if reference.type_arguments(self.ast).is_some() {
            return None;
        }
        let TsTypeNameData::IdentifierReference(identifier) =
            self.ast.ts_type_name_data(reference.type_name(self.ast))
        else {
            return None;
        };
        self.identifier_symbol(identifier)
    }
}
