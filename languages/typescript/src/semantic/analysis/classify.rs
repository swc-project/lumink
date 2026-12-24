//! Classify declaration names and syntax-local identifier roles.

use super::state::{
    MemberFact, PendingReference, PendingShorthand, QualifiedNameUse, ResultSource, TypeSource,
};

use super::super::facts::{
    Occurrence, OccurrenceContext, OccurrenceProvenance, OccurrenceRole, SymbolKind,
    SymbolModifiers,
};
use super::super::type_view::{Owner, OwnerSide, TypeSummary};
use super::Analysis;
use super::ast_helpers::{const_assertion_name, span_key};
use super::calls::function_result_source;
use swc_next_ecma_ast::{
    self as ast, Ast, BindingIdentifier, ExportSpecifier, ExprData, FunctionType, GetSpan,
    IdentifierName, ImportOrExportKind, MethodDefinitionKind, NodeKindData, PrivateIdentifier,
    PropertyKind, Span as SourceSpan, TsMethodSignatureKind, TsModuleNameData, TsThisParameter,
    TsType,
};
use swc_next_ecma_semantic::{ReferenceSpace, SymbolFlags};

impl<'semantic, 'ast> Analysis<'semantic, 'ast> {
    pub(super) fn classify_binding(&mut self, identifier: BindingIdentifier) {
        let binding_symbol = self.binder.symbol_of(identifier.node_id());
        let symbol = binding_symbol.and_then(|id| self.symbol_ids.get(id).copied());
        let flags = binding_symbol.map_or(SymbolFlags::empty(), |id| self.binder.symbol(id).flags);
        let syntax_kind = match self.binding_kind() {
            SymbolKind::Variable if flags.contains(SymbolFlags::TYPE_IMPORT) => {
                SymbolKind::TypeAlias
            }
            kind => kind,
        };
        let semantic_kind = symbol_kind(flags);
        let kind = if !flags.intersects(SymbolFlags::ANY_IMPORT)
            && merged_declaration_uses_symbol_kind(syntax_kind, semantic_kind)
        {
            semantic_kind
        } else {
            syntax_kind
        };
        let is_import_equals = matches!(
            self.walk.parents.last(),
            Some(NodeKindData::TsImportEqualsDeclaration(_))
        );
        // TypeScript-Go exposes an import-equals binding as a semantic reference.
        let role = if is_import_equals {
            OccurrenceRole::Reference
        } else if kind == syntax_kind {
            OccurrenceRole::Declaration
        } else {
            OccurrenceRole::Reference
        };
        let mut modifiers = symbol_modifiers(flags);
        modifiers |= self.declaration_modifiers();
        // A catch binding has its own scope even inside a const initializer.
        modifiers |= if flags.contains(SymbolFlags::CATCH_VAR) {
            SymbolModifiers::LOCAL
        } else {
            self.declaration_scope_modifiers(kind)
        };
        let modifiers = normalize_modifiers(kind, modifiers);
        if let Some(id) = binding_symbol {
            let is_namespace_import =
                syntax_kind == SymbolKind::Namespace && flags.intersects(SymbolFlags::ANY_IMPORT);
            if syntax_kind == SymbolKind::Parameter || is_namespace_import {
                self.reference_kind_overrides.insert(id, syntax_kind);
            }
            if let Some(symbol) = symbol {
                let fact = &mut self.symbols[symbol.index()];
                fact.kind = kind;
                fact.modifiers |= modifiers;
            }
            self.collect_namespace_member(identifier, id, kind, modifiers);
        }
        self.record_occurrence(
            40,
            Occurrence {
                span: identifier.span(self.ast).into(),
                symbol,
                kind,
                role,
                context: OccurrenceContext::Syntax,
                provenance: if flags.intersects(SymbolFlags::ANY_IMPORT)
                    && binding_symbol
                        .and_then(|symbol| self.binder.ts_import_alias_target(symbol))
                        .is_none()
                {
                    OccurrenceProvenance::Unresolved
                } else {
                    OccurrenceProvenance::Binding
                },
                modifiers,
            },
        );
    }

    pub(super) fn binding_kind(&self) -> SymbolKind {
        for parent in self.walk.parents.iter().rev() {
            match parent {
                NodeKindData::TsTypeParameter(_) | NodeKindData::TsMappedType(_) => {
                    return SymbolKind::TypeParameter;
                }
                NodeKindData::FormalParameter(_)
                | NodeKindData::FormalParameterRest(_)
                | NodeKindData::TsThisParameter(_)
                | NodeKindData::TsIndexSignatureParameter(_) => return SymbolKind::Parameter,
                NodeKindData::ImportNamespaceSpecifier(_)
                | NodeKindData::TsImportEqualsDeclaration(_)
                | NodeKindData::TsModuleDeclaration(_) => {
                    return SymbolKind::Namespace;
                }
                NodeKindData::Function(_) | NodeKindData::TsFunction(_) => {
                    return SymbolKind::Function;
                }
                NodeKindData::Class(_) => return SymbolKind::Class,
                NodeKindData::TsEnumDeclaration(_) => return SymbolKind::Enum,
                NodeKindData::TsInterfaceDeclaration(_) => return SymbolKind::Interface,
                NodeKindData::TsTypeAliasDeclaration(_) => return SymbolKind::TypeAlias,
                NodeKindData::BindingProperty(_)
                | NodeKindData::ObjectPattern(_)
                | NodeKindData::ArrayPattern(_)
                | NodeKindData::AssignmentPattern(_)
                | NodeKindData::BindingRestElement(_) => {}
                _ => break,
            }
        }
        SymbolKind::Variable
    }

    pub(super) fn declaration_modifiers(&self) -> SymbolModifiers {
        let Some(parent) = self.walk.parents.last().copied() else {
            return SymbolModifiers::default();
        };
        match parent {
            NodeKindData::Function(function) if function.r#async(self.ast) => {
                SymbolModifiers::ASYNC
            }
            NodeKindData::FormalParameter(_)
                if let Some(NodeKindData::TsParameterProperty(property)) =
                    self.walk.parents.iter().rev().nth(1).copied() =>
            {
                parameter_property_modifiers(self.ast, property)
            }
            _ => SymbolModifiers::default(),
        }
    }

    pub(super) fn declaration_scope_modifiers(&self, kind: SymbolKind) -> SymbolModifiers {
        if kind == SymbolKind::Function {
            let Some(index) = self.walk.parents.len().checked_sub(1) else {
                return SymbolModifiers::default();
            };
            let is_declaration = match self.walk.parents[index] {
                NodeKindData::Function(function) => {
                    function.function_type(self.ast) == FunctionType::FunctionDeclaration
                }
                NodeKindData::TsFunction(_) => true,
                _ => false,
            };
            if !is_declaration {
                return SymbolModifiers::default();
            }
            return if matches!(
                self.declaration_container(index)
                    .map(|parent| self.walk.parents[parent]),
                Some(NodeKindData::Program(_)) | None
            ) {
                SymbolModifiers::default()
            } else {
                SymbolModifiers::LOCAL
            };
        }

        if kind != SymbolKind::Variable {
            return SymbolModifiers::default();
        }
        let Some((declaration_index, declaration)) = self
            .walk
            .parents
            .iter()
            .enumerate()
            .rev()
            .find_map(|(index, parent)| match parent {
                NodeKindData::VariableDeclaration(declaration) => Some((index, *declaration)),
                _ => None,
            })
        else {
            return SymbolModifiers::default();
        };
        // Binding immutability and the server's readonly modifier have different
        // domains: plain using is immutable, but does not carry the const bit.
        let mut modifiers = if matches!(
            declaration.kind(self.ast),
            ast::VariableKind::Const | ast::VariableKind::AwaitUsing
        ) {
            SymbolModifiers::READONLY
        } else {
            SymbolModifiers::default()
        };
        let parent_index = self.declaration_container(declaration_index);
        let parent = parent_index.map(|index| self.walk.parents[index]);
        let local = match parent {
            Some(NodeKindData::Program(_)) | None => false,
            Some(
                NodeKindData::ForStatement(_)
                | NodeKindData::ForInStatement(_)
                | NodeKindData::ForOfStatement(_),
            ) => {
                let grandparent = parent_index
                    .and_then(|index| index.checked_sub(1))
                    .map(|index| self.walk.parents[index]);
                !matches!(grandparent, Some(NodeKindData::Program(_)) | None)
            }
            _ => true,
        };
        if local {
            modifiers |= SymbolModifiers::LOCAL;
        }
        modifiers
    }

    #[inline(never)]
    pub(super) fn declaration_container(&self, index: usize) -> Option<usize> {
        let parent = index.checked_sub(1)?;
        // SWC represents exports with wrappers; TypeScript attaches the export
        // modifier directly to the declaration in its enclosing statement list.
        match self.walk.parents[parent] {
            NodeKindData::ExportNamedDeclaration(_) | NodeKindData::ExportDefaultDeclaration(_) => {
                parent.checked_sub(1)
            }
            _ => Some(parent),
        }
    }

    pub(super) fn reference_space(&self, id: ast::ReferenceId) -> ReferenceSpace {
        let reference = self.binder.reference(id);
        // Unresolved heritage expressions have no binding to color. An
        // unresolved qualifier in a type reference is still part of its type.
        if reference.resolution().symbol().is_none() {
            match self.walk.parents.last() {
                Some(NodeKindData::TsInterfaceHeritage(_) | NodeKindData::TsClassImplements(_)) => {
                    return ReferenceSpace::Value;
                }
                Some(NodeKindData::TsQualifiedName(_))
                    if matches!(
                        self.pending.qualified_names.last(),
                        Some((_, QualifiedNameUse::Type))
                    ) =>
                {
                    return ReferenceSpace::Type;
                }
                _ => {}
            }
        }
        if reference.flags.space != ReferenceSpace::Any {
            return reference.flags.space;
        }
        // Local exports resolve in Any space. Their explicit syntax and resolved
        // declaration facets determine which highlighting view is requested.
        let type_only = self.walk.parents.last().is_some_and(|parent| {
            matches!(parent, NodeKindData::ExportSpecifier(specifier)
                if specifier.export_kind(self.ast) == ImportOrExportKind::Type)
        }) || self.walk.parents.iter().rev().nth(1).is_some_and(|parent| {
            matches!(parent, NodeKindData::ExportNamedDeclaration(declaration)
                if declaration.export_kind(self.ast) == ImportOrExportKind::Type)
        });
        let has_only_type = reference.resolution().symbol().is_some_and(|symbol| {
            let flags = self.binder.symbol(symbol).flags;
            flags.intersects(SymbolFlags::TYPE_SPACE) && !flags.intersects(SymbolFlags::VALUE_SPACE)
        });
        if type_only || has_only_type {
            ReferenceSpace::Type
        } else {
            ReferenceSpace::Value
        }
    }

    pub(super) fn classify_identifier_name(&mut self, identifier: IdentifierName) {
        let is_pattern_key = matches!(
            self.walk.parents.last(),
            Some(NodeKindData::BindingProperty(_))
        );
        if let Some(reference_id) = self.binder.reference_of(identifier.node_id()) {
            self.pending.references.push(PendingReference {
                span: identifier.span(self.ast),
                reference_id,
                space: self.reference_space(reference_id),
                called: false,
                non_callable: false,
            });
        }
        if let Some(NodeKindData::ExportSpecifier(specifier)) = self.walk.parents.last().copied() {
            self.collect_export_alias(identifier, specifier);
        }
        if let Some(NodeKindData::ObjectProperty(property)) = self.walk.parents.last().copied()
            && property.shorthand(self.ast)
            && let Some(reference_id) = property
                .value(self.ast)
                .as_identifier_reference(self.ast)
                .and_then(|reference| self.binder.reference_of(reference.node_id()))
        {
            self.pending.shorthands.push(PendingShorthand {
                span: identifier.span(self.ast),
                reference_id,
            });
        }
        let (kind, modifiers, priority) = self.member_facts();
        if self.is_member_declaration_name() {
            self.collect_named_member(identifier, kind, modifiers);
        }
        self.record_occurrence(
            priority,
            Occurrence {
                span: identifier.span(self.ast).into(),
                symbol: None,
                kind,
                role: if modifiers.contains(SymbolModifiers::READONLY)
                    || priority >= 50
                    || matches!(
                        self.walk.parents.last().copied(),
                        Some(NodeKindData::ObjectProperty(_))
                    ) {
                    OccurrenceRole::Declaration
                } else {
                    OccurrenceRole::Reference
                },
                context: if is_pattern_key {
                    OccurrenceContext::Pattern
                } else {
                    OccurrenceContext::Member
                },
                // Reserve the occurrence for later source-member resolution.
                // A binding key alone is not evidence of a property declaration.
                provenance: if is_pattern_key {
                    OccurrenceProvenance::Unresolved
                } else {
                    OccurrenceProvenance::Syntax
                },
                modifiers,
            },
        );
    }

    pub(super) fn is_member_declaration_name(&self) -> bool {
        matches!(
            self.walk.parents.last().copied(),
            Some(
                NodeKindData::MethodDefinition(_)
                    | NodeKindData::TsMethodDefinition(_)
                    | NodeKindData::PropertyDefinition(_)
                    | NodeKindData::TsMethodSignature(_)
                    | NodeKindData::TsPropertySignature(_)
                    | NodeKindData::TsEnumMember(_)
                    | NodeKindData::ObjectProperty(_)
            )
        )
    }

    pub(super) fn collect_export_alias(
        &mut self,
        identifier: IdentifierName,
        specifier: ExportSpecifier,
    ) {
        if specifier.exported(self.ast).span(self.ast) != identifier.span(self.ast) {
            return;
        }
        let Some(reference_id) = self
            .binder
            .reference_of(specifier.local(self.ast).node_id())
        else {
            return;
        };
        self.pending.references.push(PendingReference {
            span: identifier.span(self.ast),
            reference_id,
            space: self.reference_space(reference_id),
            called: false,
            non_callable: false,
        });
    }

    pub(super) fn classify_private_identifier(&mut self, identifier: PrivateIdentifier) {
        let (kind, modifiers, priority) = self.member_facts();
        let span = identifier.span(self.ast);
        let key = self.ast.get_utf8(identifier.name(self.ast));
        if self.is_member_declaration_name() {
            if let Some(scope) = self.walk.private_scopes.last_mut() {
                scope.declarations.insert(key, (kind, modifiers));
            }
            let name = &self.ast.source()[span.start as usize..span.end as usize];
            self.collect_member(span, name, kind, modifiers);
        } else if let Some(scope) = self.walk.private_scopes.last_mut() {
            scope
                .references
                .push((key, self.occurrence_candidates.len()));
        }
        self.record_occurrence(
            priority,
            Occurrence {
                span: span.into(),
                symbol: None,
                kind,
                role: if priority >= 50 {
                    OccurrenceRole::Declaration
                } else {
                    OccurrenceRole::Reference
                },
                context: OccurrenceContext::Member,
                provenance: OccurrenceProvenance::Syntax,
                modifiers,
            },
        );
    }

    // A private name binds lexically, including in `#name in value`. Wait for
    // later declarations in this class before looking in the enclosing class.
    #[inline(never)]
    pub(super) fn finish_private_scope(&mut self) {
        let scope = self.walk.private_scopes.pop().unwrap();
        for (key, index) in scope.references {
            if let Some(&(kind, modifiers)) = scope.declarations.get(key) {
                let occurrence = &mut self.occurrence_candidates[index].1;
                occurrence.kind = kind;
                occurrence.modifiers = modifiers;
                occurrence.provenance = OccurrenceProvenance::TypeShape;
            } else if let Some(outer) = self.walk.private_scopes.last_mut() {
                outer.references.push((key, index));
            }
        }
    }

    pub(super) fn member_facts(&self) -> (SymbolKind, SymbolModifiers, u8) {
        let Some(parent) = self.walk.parents.last().copied() else {
            return (SymbolKind::Property, SymbolModifiers::default(), 10);
        };
        match parent {
            NodeKindData::MethodDefinition(method) => {
                if method.kind(self.ast) == MethodDefinitionKind::Constructor {
                    return (SymbolKind::Unknown, SymbolModifiers::default(), 50);
                }
                let mut modifiers = SymbolModifiers::default();
                if method.r#static(self.ast) {
                    modifiers |= SymbolModifiers::STATIC;
                }
                if method.value(self.ast).r#async(self.ast) {
                    modifiers |= SymbolModifiers::ASYNC;
                }
                let kind = if matches!(
                    method.kind(self.ast),
                    MethodDefinitionKind::Get | MethodDefinitionKind::Set
                ) {
                    SymbolKind::Property
                } else {
                    SymbolKind::Method
                };
                (kind, modifiers, 50)
            }
            NodeKindData::PropertyDefinition(property) => {
                let mut modifiers = SymbolModifiers::default();
                if property.r#static(self.ast) {
                    modifiers |= SymbolModifiers::STATIC;
                }
                if property.readonly(self.ast) {
                    modifiers |= SymbolModifiers::READONLY;
                }
                (SymbolKind::Property, modifiers, 50)
            }
            NodeKindData::TsMethodDefinition(method) => {
                if method.kind(self.ast) == MethodDefinitionKind::Constructor {
                    return (SymbolKind::Unknown, SymbolModifiers::default(), 50);
                }
                let mut modifiers = SymbolModifiers::default();
                if method.r#static(self.ast) {
                    modifiers |= SymbolModifiers::STATIC;
                }
                if method.value(self.ast).r#async(self.ast) {
                    modifiers |= SymbolModifiers::ASYNC;
                }
                let kind = if matches!(
                    method.kind(self.ast),
                    MethodDefinitionKind::Get | MethodDefinitionKind::Set
                ) {
                    SymbolKind::Property
                } else {
                    SymbolKind::Method
                };
                (kind, modifiers, 50)
            }
            NodeKindData::TsMethodSignature(_) => {
                (SymbolKind::Method, SymbolModifiers::default(), 50)
            }
            NodeKindData::TsPropertySignature(property) => {
                let modifiers = if property.readonly(self.ast) {
                    SymbolModifiers::READONLY
                } else {
                    SymbolModifiers::default()
                };
                (SymbolKind::Property, modifiers, 50)
            }
            NodeKindData::TsEnumMember(_) => {
                (SymbolKind::EnumMember, SymbolModifiers::READONLY, 50)
            }
            NodeKindData::ObjectProperty(property)
                if property.kind(self.ast) != PropertyKind::Init =>
            {
                (SymbolKind::Property, SymbolModifiers::default(), 50)
            }
            NodeKindData::ObjectProperty(property) if property.method(self.ast) => {
                let modifiers = match self.ast.expr_data(property.value(self.ast)) {
                    ExprData::Function(function) if function.r#async(self.ast) => {
                        SymbolModifiers::ASYNC
                    }
                    _ => SymbolModifiers::default(),
                };
                (SymbolKind::Method, modifiers, 50)
            }
            NodeKindData::ObjectProperty(property) if property.shorthand(self.ast) => {
                (SymbolKind::Property, SymbolModifiers::default(), 60)
            }
            _ => (SymbolKind::Property, SymbolModifiers::default(), 20),
        }
    }

    pub(super) fn collect_namespace_member(
        &mut self,
        identifier: BindingIdentifier,
        symbol: ast::SymbolId,
        kind: SymbolKind,
        modifiers: SymbolModifiers,
    ) {
        for parent in self.walk.parents.iter().rev() {
            match parent {
                NodeKindData::Function(function) => {
                    if function
                        .id(self.ast)
                        .is_some_and(|own| own.span(self.ast) == identifier.span(self.ast))
                    {
                        continue;
                    }
                    return;
                }
                NodeKindData::Class(class) => {
                    if class
                        .id(self.ast)
                        .is_some_and(|own| own.span(self.ast) == identifier.span(self.ast))
                    {
                        continue;
                    }
                    return;
                }
                NodeKindData::TsModuleDeclaration(module) => {
                    if module.id(self.ast).span(self.ast) == identifier.span(self.ast) {
                        continue;
                    }
                    let TsModuleNameData::BindingIdentifier(owner_identifier) =
                        self.ast.ts_module_name_data(module.id(self.ast))
                    else {
                        return;
                    };
                    let Some(owner_symbol) = self.binder.symbol_of(owner_identifier.node_id())
                    else {
                        return;
                    };
                    let name = self.ast.get_utf8(identifier.name(self.ast));
                    // The binder accounts for implicit exports in ambient namespaces.
                    if self
                        .binder
                        .ts_namespace_member(owner_symbol, name.as_bytes())
                        != Some(symbol)
                    {
                        return;
                    }
                    let owner = Owner::symbol(owner_symbol, OwnerSide::Namespace);
                    self.types.members.insert(
                        (owner, name),
                        MemberFact {
                            span: identifier.span(self.ast),
                            symbol: Some(symbol),
                            kind,
                            modifiers,
                            source: None,
                            call_result: None,
                        },
                    );
                    return;
                }
                _ => {}
            }
        }
    }

    pub(super) fn collect_named_member(
        &mut self,
        identifier: IdentifierName,
        kind: SymbolKind,
        modifiers: SymbolModifiers,
    ) {
        self.collect_member(
            identifier.span(self.ast),
            self.ast.get_utf8(identifier.name(self.ast)),
            kind,
            modifiers,
        );
    }

    #[inline(never)]
    pub(super) fn collect_member(
        &mut self,
        span: SourceSpan,
        name: &'ast str,
        kind: SymbolKind,
        modifiers: SymbolModifiers,
    ) {
        if kind == SymbolKind::Unknown {
            return;
        }
        let source = self.member_type_source();
        let call_result = self.member_call_result_source();
        let owners = self.member_owners(modifiers);
        for owner in owners.into_iter().flatten() {
            self.types.members.insert(
                (owner, name),
                MemberFact {
                    span,
                    symbol: None,
                    kind,
                    modifiers,
                    source,
                    call_result,
                },
            );
        }
    }

    pub(super) fn member_type_source(&self) -> Option<TypeSource> {
        match self.walk.parents.last().copied()? {
            NodeKindData::PropertyDefinition(property) => property
                .type_annotation(self.ast)
                .map(|annotation| TypeSource::Type(annotation.type_annotation(self.ast)))
                .or_else(|| property.value(self.ast).map(TypeSource::Expr)),
            NodeKindData::TsPropertySignature(property) => property
                .type_annotation(self.ast)
                .map(|annotation| TypeSource::Type(annotation.type_annotation(self.ast))),
            NodeKindData::ObjectProperty(property)
                if property.kind(self.ast) == PropertyKind::Init =>
            {
                Some(TypeSource::Expr(property.value(self.ast)))
            }
            _ => None,
        }
    }

    pub(super) fn member_call_result_source(&self) -> Option<ResultSource> {
        let annotation = match self.walk.parents.last().copied()? {
            NodeKindData::MethodDefinition(method)
                if method.kind(self.ast) == MethodDefinitionKind::Method =>
            {
                return function_result_source(self.ast, method.value(self.ast));
            }
            NodeKindData::TsMethodDefinition(method)
                if method.kind(self.ast) == MethodDefinitionKind::Method =>
            {
                method.value(self.ast).return_type(self.ast)
            }
            NodeKindData::TsMethodSignature(method)
                if method.kind(self.ast) == TsMethodSignatureKind::Method =>
            {
                method.return_type(self.ast)
            }
            _ => None,
        }?;
        Some(ResultSource::Type(annotation.type_annotation(self.ast)))
    }

    pub(super) fn member_owners(&self, modifiers: SymbolModifiers) -> [Option<Owner>; 2] {
        for parent in self.walk.parents.iter().rev() {
            match parent {
                NodeKindData::Class(class) => {
                    let side = if modifiers.contains(SymbolModifiers::STATIC) {
                        OwnerSide::Static
                    } else {
                        OwnerSide::Instance
                    };
                    let declared = class
                        .id(self.ast)
                        .and_then(|id| self.binder.symbol_of(id.node_id()))
                        .map(|symbol| Owner::symbol(symbol, side));
                    let contextual = self
                        .types
                        .class_expression_owners
                        .get(&span_key(class.span(self.ast)))
                        .map(|symbol| Owner::symbol(*symbol, side))
                        .filter(|owner| Some(*owner) != declared);
                    return [declared, contextual];
                }
                NodeKindData::TsInterfaceDeclaration(interface) => {
                    let owner = self
                        .binder
                        .symbol_of(interface.id(self.ast).node_id())
                        .map(|symbol| Owner::symbol(symbol, OwnerSide::Instance));
                    return [owner, None];
                }
                NodeKindData::TsEnumDeclaration(enumeration) => {
                    let owner = self
                        .binder
                        .symbol_of(enumeration.id(self.ast).node_id())
                        .map(|symbol| Owner::symbol(symbol, OwnerSide::Namespace));
                    return [owner, None];
                }
                NodeKindData::ObjectExpression(object) => {
                    let owner = self
                        .types
                        .object_literal_owners
                        .get(&span_key(object.span(self.ast)))
                        .map(|shape| Owner::anonymous(*shape, OwnerSide::Object));
                    return [owner, None];
                }
                NodeKindData::TsTypeLiteral(literal) => {
                    let owner = self
                        .types
                        .type_literal_owners
                        .get(&span_key(literal.span(self.ast)))
                        .map(|shape| Owner::anonymous(*shape, OwnerSide::Instance));
                    return [owner, None];
                }
                _ => {}
            }
        }
        [None, None]
    }

    pub(super) fn classify_this_parameter(&mut self, parameter: TsThisParameter) {
        self.record_occurrence(
            50,
            Occurrence {
                span: SourceSpan::new(
                    parameter.span(self.ast).start,
                    parameter.span(self.ast).start + 4,
                )
                .into(),
                symbol: None,
                kind: SymbolKind::Parameter,
                role: OccurrenceRole::Declaration,
                context: OccurrenceContext::Syntax,
                provenance: OccurrenceProvenance::Syntax,
                modifiers: SymbolModifiers::default(),
            },
        );
    }

    pub(super) fn classify_const_assertion(&mut self, annotation: TsType) {
        let Some(identifier) = const_assertion_name(self.ast, annotation) else {
            return;
        };
        self.record_occurrence(
            50,
            Occurrence {
                span: identifier.span(self.ast).into(),
                symbol: None,
                kind: SymbolKind::TypeAlias,
                role: OccurrenceRole::Reference,
                context: OccurrenceContext::Type,
                provenance: OccurrenceProvenance::Syntax,
                modifiers: SymbolModifiers::default(),
            },
        );
    }

    pub(super) fn record_occurrence(&mut self, priority: u8, occurrence: Occurrence) {
        self.occurrence_candidates.push((priority, occurrence));
    }
}

pub(super) fn symbol_kind(flags: SymbolFlags) -> SymbolKind {
    if flags.contains(SymbolFlags::CLASS) {
        SymbolKind::Class
    } else if flags.intersects(SymbolFlags::REGULAR_ENUM | SymbolFlags::CONST_ENUM) {
        SymbolKind::Enum
    } else if flags.contains(SymbolFlags::TYPE_ALIAS) || flags.contains(SymbolFlags::TYPE_IMPORT) {
        SymbolKind::TypeAlias
    } else if flags.contains(SymbolFlags::INTERFACE) {
        SymbolKind::Interface
    } else if flags.contains(SymbolFlags::TYPE_PARAMETER) {
        SymbolKind::TypeParameter
    } else if flags.contains(SymbolFlags::ENUM_MEMBER) {
        SymbolKind::EnumMember
    } else if flags.contains(SymbolFlags::FUNCTION) {
        SymbolKind::Function
    } else if flags.contains(SymbolFlags::NAMESPACE_MODULE)
        || flags.contains(SymbolFlags::VALUE_MODULE)
    {
        SymbolKind::Namespace
    } else {
        SymbolKind::Variable
    }
}

pub(super) fn merged_declaration_uses_symbol_kind(
    syntax_kind: SymbolKind,
    semantic_kind: SymbolKind,
) -> bool {
    syntax_kind != semantic_kind
        && matches!(
            syntax_kind,
            SymbolKind::Namespace | SymbolKind::Interface | SymbolKind::Variable
        )
        && matches!(
            semantic_kind,
            SymbolKind::Class
                | SymbolKind::Function
                | SymbolKind::Enum
                | SymbolKind::TypeAlias
                | SymbolKind::Variable
        )
}

pub(super) fn reference_kind(flags: SymbolFlags, space: ReferenceSpace) -> SymbolKind {
    if flags.contains(SymbolFlags::CLASS) {
        SymbolKind::Class
    } else if flags.intersects(SymbolFlags::REGULAR_ENUM | SymbolFlags::CONST_ENUM) {
        SymbolKind::Enum
    } else if flags.contains(SymbolFlags::TYPE_ALIAS) || flags.contains(SymbolFlags::TYPE_IMPORT) {
        SymbolKind::TypeAlias
    } else if flags.contains(SymbolFlags::TYPE_PARAMETER) {
        SymbolKind::TypeParameter
    } else if flags.contains(SymbolFlags::ENUM_MEMBER) {
        SymbolKind::EnumMember
    } else if space == ReferenceSpace::Type && flags.contains(SymbolFlags::INTERFACE) {
        SymbolKind::Interface
    } else if space == ReferenceSpace::Type && !flags.intersects(SymbolFlags::TYPE_SPACE) {
        SymbolKind::TypeAlias
    } else if flags.contains(SymbolFlags::FUNCTION) {
        SymbolKind::Function
    } else if flags.contains(SymbolFlags::NAMESPACE_MODULE)
        || flags.contains(SymbolFlags::VALUE_MODULE)
    {
        SymbolKind::Namespace
    } else {
        SymbolKind::Variable
    }
}

pub(super) fn symbol_modifiers(flags: SymbolFlags) -> SymbolModifiers {
    let mut modifiers = SymbolModifiers::default();
    if flags.contains(SymbolFlags::ENUM_MEMBER) {
        modifiers |= SymbolModifiers::READONLY;
    }
    modifiers
}

pub(super) fn reference_context(space: ReferenceSpace) -> OccurrenceContext {
    match space {
        ReferenceSpace::Namespace => OccurrenceContext::Namespace,
        ReferenceSpace::Type | ReferenceSpace::Typeof => OccurrenceContext::Type,
        ReferenceSpace::Value | ReferenceSpace::Any => OccurrenceContext::Value,
    }
}

pub(super) fn parameter_property_modifiers(
    ast: &Ast<'_>,
    property: ast::TsParameterProperty,
) -> SymbolModifiers {
    if property.readonly(ast) {
        SymbolModifiers::READONLY
    } else {
        SymbolModifiers::default()
    }
}

pub(super) fn classify_type_summary(
    kind: SymbolKind,
    shape: TypeSummary,
    called: bool,
) -> SymbolKind {
    if !matches!(
        kind,
        SymbolKind::Variable | SymbolKind::Property | SymbolKind::Parameter
    ) {
        return kind;
    }
    if kind != SymbolKind::Parameter && shape.constructable {
        return SymbolKind::Class;
    }
    if shape.callable && (!shape.has_properties || called) {
        return if kind == SymbolKind::Property {
            SymbolKind::Method
        } else {
            SymbolKind::Function
        };
    }
    kind
}

pub(super) fn normalize_modifiers(kind: SymbolKind, modifiers: SymbolModifiers) -> SymbolModifiers {
    if matches!(kind, SymbolKind::Class | SymbolKind::Interface) {
        modifiers.without(SymbolModifiers::READONLY)
    } else {
        modifiers
    }
}
