//! Declaration, signature and type contexts from native parser nodes.

use swc_next_ecma_ast::{
    ArrowFunctionExpression, Class, ExportNamedDeclaration, GetSpan, ImportDeclaration,
    ImportDeclarationSpecifierData, ImportOrExportKind, MethodDefinition, MethodDefinitionKind,
    PropertyKey, Span, SubRange, TsCallSignatureDeclaration, TsFunction, TsFunctionType,
    TsInterfaceDeclaration, TsMethodDefinition, TsMethodSignature, TsNamedTupleMember, TsType,
    TsTypeAliasDeclaration, TsTypeAnnotation,
};
use swc_next_ecma_parser::TokenTag;

use super::{Collector, lexical, scopes};

impl Collector<'_, '_> {
    pub(super) fn exported(&self, span: Span) -> Span {
        self.exports.get(&span).copied().unwrap_or(span)
    }

    pub(super) fn export(&mut self, declaration: ExportNamedDeclaration) {
        if let Some(inner) = declaration.declaration(self.ast) {
            self.exports
                .insert(inner.span(self.ast), declaration.span(self.ast));
        } else {
            self.plan.add(
                self.statement(declaration.span(self.ast)),
                scopes!("meta.export.ts"),
            );
        }
    }

    fn statement(&self, mut span: Span) -> Span {
        if self
            .ast
            .source()
            .as_bytes()
            .get(span.end.saturating_sub(1) as usize)
            == Some(&b';')
        {
            span.end -= 1;
        }
        span
    }

    fn indentation(&self, start: u32) -> u32 {
        // Member contexts own their leading horizontal gap, including inline
        // members. Scan only that gap rather than the full line/file prefix.
        let bytes = self.ast.source().as_bytes();
        let mut start = start as usize;
        while start > 0 && matches!(bytes[start - 1], b' ' | b'\t') {
            start -= 1;
        }
        start as u32
    }

    fn member_span(&self, span: Span, indentation: bool) -> Span {
        let mut span = self.statement(span);
        if indentation {
            span.start = self.indentation(span.start);
        }
        span
    }

    pub(super) fn import(&mut self, import: ImportDeclaration) {
        let ast = self.ast;
        let span = self.statement(import.span(ast));
        self.plan.add(span, scopes!("meta.import.ts"));
        let source_start = import.source(ast).span(ast).start;
        let header = &ast.source()[span.start as usize..source_start as usize];
        if import.import_kind(ast) == ImportOrExportKind::Type
            && let Some(offset) = header.find("type")
        {
            let start = span.start + offset as u32;
            self.name(
                Span::new(start, start + 4),
                scopes!("keyword.control.type.ts"),
            );
        }
        if let (Some(left), Some(right)) = (header.find('{'), header.rfind('}')) {
            self.plan.add(
                Span::new(span.start + left as u32, span.start + right as u32 + 1),
                scopes!("meta.block.ts"),
            );
        }
        if let Some(offset) = header.find('*') {
            let start = span.start + offset as u32;
            self.name(
                Span::new(start, start + 1),
                scopes!("constant.language.import-export-all.ts"),
            );
        }
        for index in import.specifiers(ast).iter() {
            let local =
                match ast.import_declaration_specifier_data(ast.get_node_in_sub_range(index)) {
                    ImportDeclarationSpecifierData::ImportSpecifier(specifier) => {
                        let local = specifier.local(ast);
                        if let Some(imported) = specifier.imported(ast).as_identifier_name(ast)
                            && imported.span(ast) != local.span(ast)
                        {
                            self.name(imported.span(ast), scopes!("variable.other.readwrite.ts"));
                        }
                        local
                    }
                    ImportDeclarationSpecifierData::ImportDefaultSpecifier(specifier) => {
                        specifier.local(ast)
                    }
                    ImportDeclarationSpecifierData::ImportNamespaceSpecifier(specifier) => {
                        specifier.local(ast)
                    }
                };
            self.name(
                local.span(ast),
                scopes!("variable.other.readwrite.alias.ts"),
            );
        }
    }

    pub(super) fn interface(&mut self, declaration: TsInterfaceDeclaration) {
        let ast = self.ast;
        self.plan.add(
            self.exported(declaration.span(ast)),
            scopes!("meta.interface.ts"),
        );
        self.name(
            declaration.id(ast).span(ast),
            scopes!("entity.name.type.interface.ts"),
        );
    }

    pub(super) fn class(&mut self, declaration: Class) {
        let ast = self.ast;
        // A decorator can precede the export keyword that starts this scope.
        self.plan.after_prefix(
            self.exported(declaration.span(ast)),
            scopes!("meta.class.ts"),
        );
        if let Some(name) = declaration.id(ast) {
            self.name(name.span(ast), scopes!("entity.name.type.class.ts"));
        }
    }

    pub(super) fn type_alias(&mut self, declaration: TsTypeAliasDeclaration) {
        let ast = self.ast;
        self.plan.add(
            self.statement(self.exported(declaration.span(ast))),
            scopes!("meta.type.declaration.ts"),
        );
        self.name(
            declaration.id(ast).span(ast),
            scopes!("entity.name.type.alias.ts"),
        );
    }

    pub(super) fn type_parameters(&mut self, span: Span) {
        self.brackets(
            span,
            scopes!("meta.type.parameters.ts"),
            scopes!("punctuation.definition.typeparameters.begin.ts"),
            scopes!("punctuation.definition.typeparameters.end.ts"),
        );
    }

    fn return_type(&mut self, annotation: Option<TsTypeAnnotation>, end: u32) {
        if let Some(annotation) = annotation {
            let span = annotation.span(self.ast);
            self.annotations.insert(
                span,
                (Span::new(span.start, end), scopes!("meta.return.type.ts")),
            );
        }
    }

    pub(super) fn method(&mut self, method: MethodDefinition) {
        let ast = self.ast;
        let function = method.value(ast);
        self.plan.add(
            self.member_span(method.span(ast), true),
            scopes!("meta.method.declaration.ts"),
        );
        self.name(
            method.key(ast).span(ast),
            if method.kind(ast) == MethodDefinitionKind::Constructor {
                scopes!("storage.type.ts")
            } else {
                scopes!("meta.definition.method.ts", "entity.name.function.ts")
            },
        );
        self.return_type(
            function.return_type(ast),
            function.body(ast).span(ast).start,
        );
    }

    pub(super) fn declared_method(&mut self, method: TsMethodDefinition) {
        let ast = self.ast;
        let function = method.value(ast);
        let span = self.member_span(method.span(ast), true);
        self.plan.add(span, scopes!("meta.method.declaration.ts"));
        self.name(
            method.key(ast).span(ast),
            if method.kind(ast) == MethodDefinitionKind::Constructor {
                scopes!("storage.type.ts")
            } else {
                scopes!("meta.definition.method.ts", "entity.name.function.ts")
            },
        );
        self.return_type(function.return_type(ast), span.end);
    }

    pub(super) fn declared_function(&mut self, function: TsFunction) {
        let ast = self.ast;
        if let Some(name) = function.id(ast) {
            let span = self.statement(self.exported(function.span(ast)));
            self.plan.add(span, scopes!("meta.function.ts"));
            self.name(
                name.span(ast),
                scopes!("meta.definition.function.ts", "entity.name.function.ts"),
            );
            self.return_type(function.return_type(ast), span.end);
        }
    }

    pub(super) fn method_signature(&mut self, method: TsMethodSignature) {
        let ast = self.ast;
        let span = self.member_span(method.span(ast), true);
        self.plan.add(span, scopes!("meta.method.declaration.ts"));
        self.name(
            method.key(ast).span(ast),
            scopes!("meta.definition.method.ts", "entity.name.function.ts"),
        );
        self.return_type(method.return_type(ast), span.end);
    }

    pub(super) fn call_signature(&mut self, method: TsCallSignatureDeclaration) {
        let ast = self.ast;
        let span = self.member_span(method.span(ast), true);
        self.plan.add(span, scopes!("meta.method.declaration.ts"));
        self.return_type(method.return_type(ast), span.end);
    }

    pub(super) fn field(&mut self, span: Span, key: PropertyKey, readonly: bool, optional: bool) {
        let ast = self.ast;
        let mut span = self.member_span(span, !readonly);
        span.end = self.tail(
            span.end,
            &[TokenTag::Semicolon, TokenTag::Comma, TokenTag::RightBrace],
        );
        self.plan.add(span, scopes!("meta.field.declaration.ts"));
        self.name(
            key.span(ast),
            scopes!("meta.definition.property.ts", "variable.object.property.ts"),
        );
        if optional
            && let Some(token) = self
                .index
                .after(key.span(ast).end)
                .filter(|token| token.tag() == TokenTag::Question)
        {
            self.name(token.span(), scopes!("keyword.operator.optional.ts"));
        }
    }

    pub(super) fn field_modifiers(&mut self, field: swc_next_ecma_ast::PropertyDefinition) {
        let ast = self.ast;
        let start = field
            .decorators(ast)
            .iter()
            .next_back()
            .map_or(field.span(ast).start, |index| {
                ast.get_node_in_sub_range(index).span(ast).end
            });
        let mut end = field.key(ast).span(ast).start;
        while let Some(token) = self
            .index
            .before(end)
            .filter(|token| token.span().start >= start)
        {
            let span = token.span();
            let text = &ast.source()[span.start as usize..span.end as usize];
            let scopes = match text {
                "accessor" if field.accessor(ast) => scopes!("storage.type.property.ts"),
                "static" | "readonly" | "public" | "private" | "protected" | "abstract"
                | "declare" | "override" => scopes!("storage.modifier.ts"),
                _ => scopes!(),
            };
            if !scopes.typescript.is_empty()
                && scopes.typescript != lexical::classify(token.tag(), text).typescript
            {
                self.name(span, scopes);
            }
            end = span.start;
        }
    }

    pub(super) fn named_tuple(&mut self, member: TsNamedTupleMember) {
        let ast = self.ast;
        self.name(member.label(ast).span(ast), scopes!("entity.name.label.ts"));
        if let Some(colon) = self
            .index
            .before(member.element_type(ast).span(ast).start)
            .filter(|token| token.tag() == TokenTag::Colon)
        {
            self.name(colon.span(), scopes!("punctuation.separator.label.ts"));
        }
        if member.optional(ast)
            && let Some(question) = self
                .index
                .after(member.label(ast).span(ast).end)
                .filter(|token| token.tag() == TokenTag::Question)
        {
            self.name(question.span(), scopes!("keyword.operator.optional.ts"));
        }
    }

    pub(super) fn function_type(&mut self, function: TsFunctionType) {
        let ast = self.ast;
        self.plan.add(
            Span::new(function.span(ast).start, function.params(ast).span(ast).end),
            scopes!("meta.type.function.ts"),
        );
        let annotation = function.return_type(ast).span(ast);
        self.annotations.insert(
            annotation,
            (
                Span::new(annotation.start, function.span(ast).end),
                scopes!("meta.type.function.return.ts"),
            ),
        );
    }

    pub(super) fn type_operators(&mut self, types: SubRange<TsType>) {
        for index in types.iter() {
            let span = self.ast.get_node_in_sub_range(index).span(self.ast);
            if let Some(token) = self
                .index
                .before(span.start)
                .filter(|token| matches!(token.tag(), TokenTag::BitwiseAnd | TokenTag::BitwiseOr))
            {
                self.name(token.span(), scopes!("keyword.operator.type.ts"));
            }
        }
    }

    pub(super) fn arrow(&mut self, arrow: ArrowFunctionExpression) {
        let ast = self.ast;
        let span = arrow.span(ast);
        let mut start = span.start;
        if let Some(previous) = self
            .index
            .before(start)
            .filter(|token| matches!(token.tag(), TokenTag::Assign | TokenTag::Colon))
        {
            start = previous.span().end;
        }
        let body = arrow.body(ast).span(ast);
        let end = if arrow.expression(ast) {
            body.start
        } else {
            body.end
        };
        self.plan
            .add(Span::new(start, end), scopes!("meta.arrow.ts"));
    }
}
