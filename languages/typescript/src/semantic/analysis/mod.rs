//! Collect declarations, resolve local evidence, and produce identifier occurrences.

#[cfg(test)]
use super::facts::SemanticModel;
use super::facts::{Occurrence, SymbolId, SymbolKind};
use super::occurrence_set::Candidate;
use super::symbol_table::SymbolTable;
use classify::{symbol_kind, symbol_modifiers};
#[cfg(test)]
use state::ResolvedFacts;
use state::{DeferredUses, SymbolState, TraversalState, TypeEvidence};
#[cfg(test)]
use swc_next_ecma_ast::AstCtx;
use swc_next_ecma_ast::{self as ast, Ast, NodeKind};
#[cfg(test)]
use swc_next_ecma_semantic::AnalyzeOptions;
use swc_next_ecma_semantic::Semantic;

mod ast_helpers;
mod calls;
mod classify;
mod contextual;
mod declarations;
mod expressions;
mod inheritance;
mod library;
mod mapped_types;
mod members;
mod narrowing;
mod patterns;
mod projections;
mod query;
mod resolve;
mod sequences;
mod state;
mod types;
mod walk;

#[cfg(test)]
mod tests;

#[cfg(test)]
fn analyze(context: &AstCtx<'_>) -> SemanticModel {
    analyze_with(context, true, |facts, semantic| {
        facts.snapshot(crate::ast::read(context), semantic)
    })
}

#[cfg(test)]
pub(crate) fn collect_occurrences(context: &AstCtx<'_>, builtins: bool) -> Vec<Occurrence> {
    analyze_with(context, builtins, |facts, _| facts.occurrences)
}

#[cfg(test)]
fn analyze_with<T>(
    context: &AstCtx<'_>,
    builtins: bool,
    project: impl FnOnce(ResolvedFacts, &Semantic<'_>) -> T,
) -> T {
    let binding = swc_next_ecma_semantic::analyze(context, AnalyzeOptions::default()).semantic;
    let ast = crate::ast::read(binding.ctx());
    let binder = binding.semantic();
    let mut analysis = Analysis::new(ast, binder, builtins);
    crate::walk::collect(ast, &mut analysis);
    project(analysis.finish(), binder)
}

pub(crate) struct Analysis<'semantic, 'ast> {
    builtins_enabled: bool,
    declarations_complete: bool,
    walk: TraversalState<'ast>,
    pending: DeferredUses<'ast>,
    types: TypeEvidence<'ast>,
    ast: &'semantic Ast<'ast>,
    binder: &'semantic Semantic<'ast>,
    symbols: Vec<SymbolState>,
    symbol_ids: SymbolTable<SymbolId>,
    binding_symbols: Vec<ast::SymbolId>,
    occurrence_candidates: Vec<Candidate>,
    reference_kind_overrides: SymbolTable<SymbolKind>,
    narrowing: narrowing::Branches<'ast>,
    #[cfg(test)]
    summary_passes: usize,
}

impl<'semantic, 'ast> Analysis<'semantic, 'ast> {
    pub(crate) fn new(
        ast: &'semantic Ast<'ast>,
        semantic: &'semantic Semantic<'ast>,
        builtins_enabled: bool,
    ) -> Self {
        let symbol_count = semantic.iter_symbols().count();
        let mut symbols = Vec::with_capacity(symbol_count);
        let mut symbol_ids = SymbolTable::new(symbol_count);
        let mut binding_symbols = Vec::with_capacity(symbol_count);
        for entry in semantic.iter_symbols() {
            let declaration = semantic.declaration(entry.symbol.declaration);
            if ast.node_kind(declaration.node) == NodeKind::Program {
                continue;
            }
            let id = SymbolId::from_index(symbols.len());
            let flags = entry.symbol.flags;
            let modifiers = symbol_modifiers(flags);
            symbols.push(SymbolState {
                kind: symbol_kind(flags),
                modifiers,
            });
            symbol_ids.insert(entry.id, id);
            binding_symbols.push(entry.id);
        }
        Self {
            builtins_enabled,
            declarations_complete: false,
            types: TypeEvidence::new(symbol_count),
            pending: DeferredUses::new(semantic.iter_references().count()),
            walk: TraversalState::new(),
            ast,
            binder: semantic,
            symbols,
            symbol_ids,
            binding_symbols,
            occurrence_candidates: Vec::with_capacity(symbol_count),
            reference_kind_overrides: SymbolTable::new(symbol_count),
            narrowing: narrowing::Branches::default(),
            #[cfg(test)]
            summary_passes: 0,
        }
    }

    pub(crate) fn into_occurrences(self) -> Vec<Occurrence> {
        self.finish().occurrences
    }
}
