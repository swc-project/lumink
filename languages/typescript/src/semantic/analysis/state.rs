//! Declaration indexes, deferred uses, and traversal state owned by one analysis.

use super::super::facts::{Occurrence, SymbolKind, SymbolModifiers};
#[cfg(test)]
use super::super::facts::{SemanticModel, Symbol};
use super::super::symbol_table::SymbolTable;
use super::super::type_view::{
    AnonymousOwnerId, BaseSource, Owner, OwnerInstance, TypeSummary, TypeView,
};
use super::mapped_types::PropertyKeys;
use super::projections::Projections;
use super::query::ActiveQuery;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
#[cfg(test)]
use swc_next_ecma_ast::Ast;
use swc_next_ecma_ast::{
    self as ast, BindingIdentifier, Expr, FormalParameters, IdentifierName, MemberExpression,
    NodeKindData, Span as SourceSpan, SubRange, TsQualifiedName, TsType, TsTypeAnnotation,
    TsTypeElement, TsTypeParameterDeclaration,
};
use swc_next_ecma_semantic::ReferenceSpace;
#[cfg(test)]
use swc_next_ecma_semantic::Semantic;

use super::{contextual, narrowing};

#[derive(Clone, Copy)]
pub(super) struct DeclaredFunction {
    pub(super) id: Option<BindingIdentifier>,
    pub(super) type_parameters: Option<TsTypeParameterDeclaration>,
    pub(super) params: FormalParameters,
    pub(super) return_type: Option<TsTypeAnnotation>,
    pub(super) body: Option<ast::FunctionBody>,
    pub(super) eligible: bool,
}

#[derive(Clone, Copy)]
pub(super) struct PendingReference {
    pub(super) span: SourceSpan,
    pub(super) reference_id: ast::ReferenceId,
    pub(super) space: ReferenceSpace,
    pub(super) called: bool,
    pub(super) non_callable: bool,
}

#[derive(Clone, Copy)]
pub(super) enum TypeSource {
    Expr(Expr),
    This(Owner),
    Type(TsType),
    ContextualType(TsType, usize),
    Projection(usize),
    Signatures(SubRange<TsTypeElement>),
}

#[derive(Clone, Copy)]
pub(super) enum ResultSource {
    Type(TsType),
    Expr(Expr),
    Body(ast::FunctionBody),
}

#[derive(Clone, Copy)]
pub(super) struct PendingType {
    pub(super) symbol: ast::SymbolId,
    pub(super) source: TypeSource,
}

pub(super) struct PendingPattern {
    pub(super) pattern: ast::BindingPattern,
    pub(super) source: TypeSource,
    pub(super) this_owner: Option<Owner>,
}

#[derive(Clone, Copy)]
pub(super) enum AliasTarget {
    Symbol(ast::SymbolId),
    Cycle,
}

#[derive(Clone, Copy)]
pub(super) struct PendingShorthand {
    pub(super) span: SourceSpan,
    pub(super) reference_id: ast::ReferenceId,
}

#[derive(Clone, Copy)]
pub(super) struct MemberFact {
    pub(super) span: SourceSpan,
    pub(super) symbol: Option<ast::SymbolId>,
    pub(super) kind: SymbolKind,
    pub(super) modifiers: SymbolModifiers,
    pub(super) source: Option<TypeSource>,
    pub(super) call_result: Option<ResultSource>,
}

#[derive(Clone)]
pub(super) struct MemberResolution {
    pub(super) fact: Option<MemberFact>,
    pub(super) value: TypeView,
}

#[derive(Clone, Copy)]
pub(super) enum ObjectOverlay {
    Spread(Expr),
    Unknown,
}

#[derive(Default)]
pub(super) struct ObjectMembers<'ast> {
    pub(super) own: HashMap<Cow<'ast, str>, usize>,
    pub(super) overlays: Vec<(usize, ObjectOverlay)>,
}

pub(super) struct ObjectLookup<'lookup, 'ast> {
    pub(super) instance: Cow<'lookup, OwnerInstance>,
    pub(super) overlays: &'lookup [(usize, ObjectOverlay)],
    pub(super) own: bool,
    pub(super) _active: Option<ActiveQuery<'lookup, 'ast>>,
}

impl<'lookup, 'ast> ObjectLookup<'lookup, 'ast> {
    pub(super) fn new(
        instance: Cow<'lookup, OwnerInstance>,
        members: &'lookup ObjectMembers<'ast>,
        name: &str,
        active: Option<ActiveQuery<'lookup, 'ast>>,
    ) -> Self {
        let own = members.own.get(name);
        let start = own.map_or(0, |own| {
            members.overlays.partition_point(|(index, _)| index <= own)
        });
        Self {
            instance,
            overlays: &members.overlays[start..],
            own: own.is_some(),
            _active: active,
        }
    }
}

pub(super) enum MemberLookup {
    Present(MemberResolution),
    Absent,
    Unknown,
}

#[derive(Clone)]
pub(super) struct DirectGenericSignature {
    pub(super) declared_type_parameters: Vec<ast::SymbolId>,
    pub(super) parameter_type_parameters: Vec<ast::SymbolId>,
    pub(super) result: ResultSource,
}

#[derive(Clone)]
pub(super) enum GenericFunctionFact {
    Eligible(DirectGenericSignature),
    Rejected,
}

pub(super) enum GenericInference {
    NotApplicable,
    Resolved(TypeView),
    Rejected,
}

#[derive(Clone, Copy)]
pub(super) struct PendingMemberAccess<'ast> {
    pub(super) span: SourceSpan,
    pub(super) object: Expr,
    pub(super) member: MemberExpression,
    pub(super) name: Option<&'ast str>,
    pub(super) called: bool,
    pub(super) this_owner: Option<Owner>,
    pub(super) narrowed: Option<narrowing::BranchId>,
}

#[derive(Clone, Copy)]
pub(super) enum MemberStep {
    Named(IdentifierName),
    TupleIndex(usize),
    Computed(Expr),
}

#[derive(Clone, Copy)]
pub(super) enum QualifiedNameUse {
    Type,
    Value(Option<Owner>),
}

#[derive(Clone, Copy)]
pub(super) struct MemberProjection {
    pub(super) fact: MemberFact,
    pub(super) summary: TypeSummary,
}

#[derive(Default)]
pub(super) struct MemberQueries<'ast> {
    pub(super) receivers: ReceiverQueries<'ast>,
    pub(super) projections: HashMap<(Receiver, &'ast str, Option<Owner>), Option<MemberProjection>>,
}

#[derive(Default)]
pub(super) struct ReceiverQueries<'ast> {
    pub(super) values: HashMap<Receiver, TypeView>,
    pub(super) discriminants:
        HashMap<(Receiver, &'ast str), Option<narrowing::Discriminants<'ast>>>,
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub(super) struct Receiver {
    pub(super) symbol: ast::SymbolId,
    pub(super) branch: Option<narrowing::BranchId>,
}

pub(super) struct SymbolState {
    pub(super) kind: SymbolKind,
    pub(super) modifiers: SymbolModifiers,
}

pub(super) struct ResolvedFacts {
    #[cfg(test)]
    pub(super) symbols: Vec<SymbolState>,
    #[cfg(test)]
    pub(super) bindings: Vec<ast::SymbolId>,
    pub(super) occurrences: Vec<Occurrence>,
}

#[cfg(test)]
impl ResolvedFacts {
    pub(super) fn snapshot(self, ast: &Ast<'_>, semantic: &Semantic<'_>) -> SemanticModel {
        let symbols = self
            .symbols
            .into_iter()
            .zip(self.bindings)
            .map(|(state, binding)| {
                let symbol = semantic.symbol(binding);
                let declaration = semantic.declaration(symbol.declaration);
                Symbol {
                    name: ast.get_wtf8(symbol.name).to_string_lossy().into_owned(),
                    kind: state.kind,
                    modifiers: state.modifiers,
                    definition: ast.span(declaration.node).into(),
                }
            })
            .collect();
        SemanticModel {
            symbols,
            occurrences: self.occurrences,
        }
    }
}

#[derive(Default)]
pub(super) struct PrivateScope<'ast> {
    pub(super) declarations: HashMap<&'ast str, (SymbolKind, SymbolModifiers)>,
    pub(super) references: Vec<(&'ast str, usize)>,
}

pub(super) struct TraversalState<'ast> {
    pub(super) parents: Vec<NodeKindData>,
    pub(super) private_scopes: Vec<PrivateScope<'ast>>,
    pub(super) this_scopes: Vec<(usize, Option<Owner>)>,
    pub(super) return_scopes: Vec<Vec<Option<Expr>>>,
    /// The nearest JSX boundary decides whether names belong to markup or JS.
    pub(super) jsx_contexts: Vec<bool>,
}

impl TraversalState<'_> {
    pub(super) fn new() -> Self {
        Self {
            parents: Vec::with_capacity(32),
            private_scopes: Vec::new(),
            this_scopes: Vec::new(),
            return_scopes: Vec::new(),
            jsx_contexts: Vec::new(),
        }
    }
}

pub(super) struct DeferredUses<'ast> {
    pub(super) ambient_imports: Vec<(ast::SymbolId, &'ast str, SourceSpan)>,
    pub(super) references: Vec<PendingReference>,
    pub(super) type_sources: Vec<PendingType>,
    pub(super) patterns: Vec<PendingPattern>,
    pub(super) shorthands: Vec<PendingShorthand>,
    pub(super) member_accesses: Vec<PendingMemberAccess<'ast>>,
    pub(super) qualified_names: Vec<(TsQualifiedName, QualifiedNameUse)>,
}

impl<'ast> DeferredUses<'ast> {
    pub(super) fn new(reference_count: usize) -> Self {
        Self {
            ambient_imports: Vec::new(),
            references: Vec::with_capacity(reference_count),
            type_sources: Vec::new(),
            patterns: Vec::new(),
            shorthands: Vec::new(),
            member_accesses: Vec::new(),
            qualified_names: Vec::new(),
        }
    }
}

pub(super) struct TypeEvidence<'ast> {
    pub(super) ambient_scopes: HashMap<ast::SymbolId, ast::ScopeId>,
    pub(super) summaries: SymbolTable<TypeSummary>,
    pub(super) value_sources: SymbolTable<TypeSource>,
    pub(super) type_sources: SymbolTable<TypeSource>,
    pub(super) value_aliases: Option<SymbolTable<AliasTarget>>,
    pub(super) type_aliases: Option<SymbolTable<AliasTarget>>,
    pub(super) type_parameters: SymbolTable<Vec<ast::SymbolId>>,
    pub(super) type_parameter_constraints: SymbolTable<TsType>,
    pub(super) tuple_prefixes: HashMap<ast::NodeId, usize>,
    pub(super) function_results: SymbolTable<ResultSource>,
    pub(super) callable_result_annotations: HashSet<ast::SymbolId>,
    pub(super) body_returns: HashMap<ast::NodeId, Vec<Option<Expr>>>,
    pub(super) generic_functions: SymbolTable<GenericFunctionFact>,
    pub(super) function_declaration_counts: SymbolTable<usize>,
    pub(super) function_parameters: HashMap<ast::SymbolId, FormalParameters>,
    pub(super) contextual: contextual::Signatures,
    pub(super) projections: Projections<'ast>,
    pub(super) property_keys: std::cell::RefCell<PropertyKeys<'ast>>,
    pub(super) bases: HashMap<Owner, Vec<BaseSource>>,
    pub(super) members: HashMap<(Owner, &'ast str), MemberFact>,
    pub(super) object_members: HashMap<Owner, ObjectMembers<'ast>>,
    pub(super) type_query_owners: HashMap<ast::NodeId, Owner>,
    pub(super) class_expression_owners: HashMap<(u32, u32), ast::SymbolId>,
    pub(super) classes_with_instance_members: HashSet<ast::SymbolId>,
    pub(super) object_expression_owners: HashMap<(u32, u32), ast::SymbolId>,
    pub(super) object_literal_owners: HashMap<(u32, u32), AnonymousOwnerId>,
    pub(super) type_literal_owners: HashMap<(u32, u32), AnonymousOwnerId>,
    pub(super) next_anonymous_owner: usize,
}

impl<'ast> TypeEvidence<'ast> {
    pub(super) fn new(symbol_count: usize) -> Self {
        Self {
            ambient_scopes: HashMap::new(),
            summaries: SymbolTable::new(symbol_count),
            value_sources: SymbolTable::new(symbol_count),
            type_sources: SymbolTable::new(symbol_count),
            value_aliases: None,
            type_aliases: None,
            type_parameters: SymbolTable::new(symbol_count),
            type_parameter_constraints: SymbolTable::new(symbol_count),
            tuple_prefixes: HashMap::new(),
            function_results: SymbolTable::new(symbol_count),
            callable_result_annotations: HashSet::new(),
            body_returns: HashMap::new(),
            generic_functions: SymbolTable::new(symbol_count),
            function_declaration_counts: SymbolTable::new(symbol_count),
            function_parameters: HashMap::new(),
            contextual: contextual::Signatures::default(),
            projections: Projections::default(),
            property_keys: std::cell::RefCell::default(),
            bases: HashMap::new(),
            members: HashMap::new(),
            object_members: HashMap::new(),
            type_query_owners: HashMap::new(),
            class_expression_owners: HashMap::new(),
            classes_with_instance_members: HashSet::new(),
            object_expression_owners: HashMap::new(),
            object_literal_owners: HashMap::new(),
            type_literal_owners: HashMap::new(),
            next_anonymous_owner: 0,
        }
    }
}
