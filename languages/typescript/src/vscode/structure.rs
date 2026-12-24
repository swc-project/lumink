//! Declaration, signature and type contexts from native parser nodes.

use swc_next_ecma_ast::{
    ArrowFunctionExpression, Class, ExportNamedDeclaration, GetSpan, ImportDeclaration,
    ImportDeclarationSpecifierData, ImportOrExportKind, MethodDefinition, MethodDefinitionKind,
    PropertyKey, Span, SubRange, TsFunction, TsFunctionType, TsIndexSignature,
    TsInterfaceDeclaration, TsMappedType, TsMethodDefinition, TsMethodSignature,
    TsNamedTupleMember, TsType, TsTypeAliasDeclaration, TsTypeAnnotation,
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
            let ast = self.ast;
            let span = self.statement(declaration.span(ast));
            self.plan.add(span, scopes!("meta.export.ts"));
            let last = declaration
                .specifiers(ast)
                .iter()
                .next_back()
                .map(|i| ast.get_node_in_sub_range(i).span(ast).end);
            self.specifier_list(span.start, declaration.export_kind(ast), None, last);
            for i in declaration.specifiers(ast).iter() {
                let specifier = ast.get_node_in_sub_range(i);
                let local = specifier.local(ast).span(ast);
                let exported = specifier.exported(ast).span(ast);
                if specifier.export_kind(ast) == ImportOrExportKind::Type {
                    self.type_keyword(specifier.span(ast));
                }
                if local != exported && specifier.local(ast).as_identifier_name(ast).is_some() {
                    self.name(local, scopes!("variable.other.readwrite.ts"));
                }
                if specifier.exported(ast).as_identifier_name(ast).is_some() {
                    self.name(exported, scopes!("variable.other.readwrite.alias.ts"));
                }
            }
        }
    }

    fn type_keyword(&mut self, span: Span) {
        self.name(
            Span::new(span.start, span.start + 4),
            scopes!("keyword.control.type.ts"),
        );
    }

    pub(super) fn statement(&self, mut span: Span) -> Span {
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

    pub(super) fn indentation(&self, start: u32) -> u32 {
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

    fn specifier_list(
        &mut self,
        start: u32,
        kind: ImportOrExportKind,
        default: Option<u32>,
        last: Option<u32>,
    ) {
        let mut end = start + 6;
        if kind == ImportOrExportKind::Type
            && let Some(token) = self.index.after(end).filter(|t| t.tag() == TokenTag::Type)
        {
            self.type_keyword(token.span());
            end = token.end();
        }
        if let Some(default) = default {
            let Some(comma) = self
                .index
                .after(default)
                .filter(|t| t.tag() == TokenTag::Comma)
            else {
                return;
            };
            end = comma.end();
        }
        let Some(open) = self.index.after(end) else {
            return;
        };
        if open.tag() == TokenTag::Star {
            self.name(
                open.span(),
                scopes!("constant.language.import-export-all.ts"),
            );
        } else if open.tag() == TokenTag::LeftBrace {
            let mut close = self.index.after(last.unwrap_or(open.end()).max(open.end()));
            if let Some(comma) = close.filter(|t| t.tag() == TokenTag::Comma) {
                close = self.index.after(comma.end());
            }
            if let Some(close) = close.filter(|t| t.tag() == TokenTag::RightBrace) {
                self.plan.add(
                    Span::new(open.start(), close.end()),
                    scopes!("meta.block.ts"),
                );
            }
        }
    }

    pub(super) fn import(&mut self, import: ImportDeclaration) {
        let ast = self.ast;
        let span = self.statement(import.span(ast));
        self.plan.add(span, scopes!("meta.import.ts"));
        let mut specifiers = import.specifiers(ast).iter();
        let last = specifiers
            .next_back()
            .map(|i| ast.get_node_in_sub_range(i).span(ast).end);
        let default = import.specifiers(ast).iter().next().and_then(|index| {
            match ast.import_declaration_specifier_data(ast.get_node_in_sub_range(index)) {
                ImportDeclarationSpecifierData::ImportDefaultSpecifier(named) => {
                    Some(named.span(ast).end)
                }
                _ => None,
            }
        });
        self.specifier_list(span.start, import.import_kind(ast), default, last);
        for index in import.specifiers(ast).iter() {
            let local =
                match ast.import_declaration_specifier_data(ast.get_node_in_sub_range(index)) {
                    ImportDeclarationSpecifierData::ImportSpecifier(specifier) => {
                        let local = specifier.local(ast);
                        if specifier.import_kind(ast) == ImportOrExportKind::Type {
                            self.type_keyword(specifier.span(ast));
                        }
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
        if let Some(export) = self.default_class.take() {
            // A decorator can precede both the export and the class. Open
            // the outer scope first when the decorator has been visited.
            self.plan
                .after_prefix(export, scopes!("meta.export.default.ts"));
        }
        if let Some(name) = declaration.id(ast) {
            self.name(name.span(ast), scopes!("entity.name.type.class.ts"));
        }
        if let Some(base) = declaration.super_class(ast) {
            self.heritage(base);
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

    pub(super) fn method_header(
        &mut self,
        mut span: Span,
        key: Span,
        computed: bool,
        constructor: bool,
    ) {
        let left = if computed {
            self.index.before(key.start)
        } else {
            None
        };
        let head = left.map_or(key.start, |t| t.start());
        if span.start == head && !self.ast.source()[head as usize..].starts_with('#') {
            span.start = self.indentation(span.start);
        }
        self.plan
            .add(self.statement(span), scopes!("meta.method.declaration.ts"));
        if let (Some(open), Some(close)) = (left, self.index.after(key.end)) {
            self.plan.after_prefix(
                Span::new(open.start(), close.end()),
                scopes!("meta.array.literal.ts"),
            );
        } else if constructor {
            self.name(key, scopes!("storage.type.ts"));
        } else {
            self.name(
                key,
                scopes!("meta.definition.method.ts", "entity.name.function.ts"),
            );
        }
        if let Some(token) = self.index.before(head) {
            let scopes = match token.tag() {
                TokenTag::Get | TokenTag::Set => scopes!("storage.type.property.ts"),
                TokenTag::Star => scopes!("keyword.generator.asterisk.ts"),
                _ => return,
            };
            self.name(token.span(), scopes);
        }
    }

    pub(super) fn method(&mut self, method: MethodDefinition) {
        let ast = self.ast;
        let function = method.value(ast);
        self.method_header(
            method.span(ast),
            method.key(ast).span(ast),
            method.computed(ast),
            method.kind(ast) == MethodDefinitionKind::Constructor,
        );
        self.return_type(
            function.return_type(ast),
            function.body(ast).span(ast).start,
        );
    }

    pub(super) fn declared_method(&mut self, method: TsMethodDefinition) {
        let ast = self.ast;
        let function = method.value(ast);
        let span = self.statement(method.span(ast));
        self.method_header(
            span,
            method.key(ast).span(ast),
            method.computed(ast),
            method.kind(ast) == MethodDefinitionKind::Constructor,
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
        let mut span = self.statement(method.span(ast));
        span.end = self.tail(span.end, &[TokenTag::RightBrace]);
        self.method_header(span, method.key(ast).span(ast), method.computed(ast), false);
        self.return_type(method.return_type(ast), span.end);
    }

    pub(super) fn call_signature(&mut self, span: Span, result: Option<TsTypeAnnotation>) {
        let span = self.member_span(span, true);
        self.plan.add(span, scopes!("meta.method.declaration.ts"));
        self.return_type(result, span.end);
    }

    pub(super) fn index_signature(&mut self, node: TsIndexSignature) {
        let ast = self.ast;
        let start = self.indentation(node.span(ast).start);
        let end = node.type_annotation(ast).span(ast).start;
        self.plan.add(
            Span::new(start, end),
            scopes!("meta.indexer.declaration.ts"),
        );
        for index in node.parameters(ast).iter() {
            self.name(
                ast.get_node_in_sub_range(index).name(ast).span(ast),
                scopes!("variable.parameter.ts"),
            );
        }
    }

    pub(super) fn mapped_type(&mut self, node: TsMappedType) {
        let ast = self.ast;
        let span = node.span(ast);
        self.plan.add(span, scopes!("meta.object.type.ts"));
        let key = node.key(ast).span(ast);
        self.name(key, scopes!("entity.name.type.ts"));
        let Some(open) = self.index.before(key.start) else {
            return;
        };
        let start = self.indentation(open.start());
        let mut end = span.end.saturating_sub(1);
        if let Some(ty) = node.type_annotation(ast)
            && let Some(colon) = self
                .index
                .before(ty.span(ast).start)
                .filter(|t| t.tag() == TokenTag::Colon)
        {
            end = colon.start();
            self.name(colon.span(), scopes!("keyword.operator.type.annotation.ts"));
            let tail = self.tail(
                ty.span(ast).end,
                &[TokenTag::Semicolon, TokenTag::RightBrace],
            );
            self.plan
                .after_prefix(Span::new(end, tail), scopes!("meta.type.annotation.ts"));
        }
        self.plan.add(
            Span::new(start, end),
            scopes!("meta.indexer.mappedtype.declaration.ts"),
        );
        if let Some(question) = self
            .index
            .before(end)
            .filter(|t| t.tag() == TokenTag::Question)
        {
            self.name(question.span(), scopes!("keyword.operator.optional.ts"));
            if let Some(sign) = self
                .index
                .before(question.start())
                .filter(|t| matches!(t.tag(), TokenTag::Plus | TokenTag::Minus))
            {
                self.name(sign.span(), scopes!("keyword.operator.type.modifier.ts"));
            }
        }
    }

    pub(super) fn field(
        &mut self,
        span: Span,
        key: PropertyKey,
        readonly: bool,
        optional: bool,
        annotation: Option<TsTypeAnnotation>,
    ) {
        let ast = self.ast;
        let mut span = self.statement(span);
        if ast
            .source()
            .as_bytes()
            .get(span.end.saturating_sub(1) as usize)
            == Some(&b',')
        {
            span.end -= 1;
        }
        let key_start = key.span(ast).start;
        let head = self.index.before(key_start);
        span.start = if readonly {
            head.map_or(span.start, |t| t.start())
        } else if head.is_some_and(|t| t.tag() == TokenTag::LeftBracket) {
            span.start
        } else {
            self.indentation(key_start)
        };
        span.end = self.inline_tail(
            span.end,
            &[TokenTag::Semicolon, TokenTag::Comma, TokenTag::RightBrace],
        );
        self.plan
            .after_prefix(span, scopes!("meta.field.declaration.ts"));
        if key.as_identifier_name(ast).is_some()
            || key.as_expr(ast).is_some_and(|expr| {
                matches!(
                    ast.expr_data(expr),
                    swc_next_ecma_ast::ExprData::PrivateIdentifier(_)
                )
            })
        {
            self.name(
                key.span(ast),
                if annotation.is_some_and(|ann| {
                    matches!(
                        ast.ts_type_data(ann.type_annotation(ast)),
                        swc_next_ecma_ast::TsTypeData::TsFunctionType(_)
                    )
                }) {
                    scopes!("meta.definition.property.ts", "entity.name.function.ts")
                } else {
                    scopes!("meta.definition.property.ts", "variable.object.property.ts")
                },
            );
        }
        if optional {
            self.optional(key.span(ast).end);
        }
    }

    pub(super) fn optional(&mut self, end: u32) {
        if let Some(token) = self
            .index
            .after(end)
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
        while end > start
            && let Some(token) = self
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
                && let lexical::Role::Plain(default) = lexical::classify(token.tag())
                && scopes.typescript != default.typescript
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
        self.plan.after_prefix(
            function.params(ast).span(ast),
            scopes!("meta.type.function.ts"),
        );
        let annotation = function.return_type(ast).span(ast);
        self.annotations.insert(
            annotation,
            (
                Span::new(
                    annotation.start,
                    self.tail(function.span(ast).end, &[TokenTag::RightBrace]),
                ),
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
        let source = ast.source();
        // In a curried arrow the outer head already owns this gap.
        let start = if matches!(
            source.as_bytes().get(span.start as usize),
            Some(b'(' | b'<')
        ) && !self
            .index
            .before(span.start)
            .is_some_and(|token| token.tag() == TokenTag::Arrow)
        {
            self.indentation(span.start)
        } else {
            span.start
        };
        let body = arrow.body(ast).span(ast);
        if let Some(annotation) = arrow.return_type(ast)
            && let Some(arrow) = self.index.before(body.start)
        {
            let span = annotation.span(ast);
            self.annotations.insert(
                span,
                (
                    Span::new(span.start, arrow.start()),
                    scopes!("meta.return.type.arrow.ts"),
                ),
            );
        }
        let expression = &source[body.start as usize..body.end as usize];
        let end = if !arrow.expression(ast)
            || expression.starts_with(['[', '<', '/'])
            || expression
                .strip_prefix('(')
                .is_some_and(|body| body.trim_start().starts_with('<'))
        {
            body.end
        } else {
            body.start
        };
        self.plan
            .add(Span::new(start, end), scopes!("meta.arrow.ts"));
    }
}
