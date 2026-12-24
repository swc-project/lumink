use swc_next_ecma_ast::{
    GetSpan, Span, TsConstructorType, TsImportType, TsImportTypeQualifierData, TsQualifiedName,
    TsQualifiedNameLeftData, TsTypeAssertion, TsTypeName, TsTypeNameData, TsTypePredicate,
    TsTypeQuery, TsTypeQueryExprNameData,
};
use swc_next_ecma_parser::TokenTag;

use super::{Collector, Scopes, scopes};

impl Collector<'_, '_> {
    pub(super) fn annotation(&mut self, span: Span, context: Option<(Span, Scopes)>) {
        let (context, scopes) = context.unwrap_or_else(|| {
            let end = self.inline_tail(
                span.end,
                &[
                    TokenTag::Assign,
                    TokenTag::Comma,
                    TokenTag::Semicolon,
                    TokenTag::RightParen,
                    TokenTag::RightBrace,
                ],
            );
            (
                Span::new(span.start, end),
                scopes!("meta.type.annotation.ts"),
            )
        });
        if scopes.typescript.is_empty() {
            return;
        }
        self.plan.add(context, scopes);
        if self.ast.source().as_bytes().get(span.start as usize) == Some(&b':') {
            self.name(
                Span::new(span.start, span.start + 1),
                scopes!("keyword.operator.type.annotation.ts"),
            );
        }
    }

    pub(super) fn type_name(&mut self, name: TsTypeName) {
        let scope = scopes!("entity.name.type.ts");
        match self.ast.ts_type_name_data(name) {
            TsTypeNameData::IdentifierReference(name) => self.name(
                name.span(self.ast),
                if self.ast.get_utf8(name.name(self.ast)) == "const" {
                    scopes!("storage.modifier.ts")
                } else {
                    scope
                },
            ),
            TsTypeNameData::TsQualifiedName(name) => self.module_path(name, scope),
        }
    }

    pub(super) fn constructor_type(&mut self, node: TsConstructorType) {
        let ast = self.ast;
        let span = node.span(ast);
        self.plan.add(
            Span::new(span.start, node.params(ast).span(ast).end),
            scopes!("meta.type.constructor.ts"),
        );
        let start = if node.r#abstract(ast) {
            self.index
                .after(span.start + 8)
                .map_or(span.start, |t| t.start())
        } else {
            span.start
        };
        self.name(
            Span::new(start, start + 3),
            scopes!("keyword.control.new.ts"),
        );
        let annotation = node.return_type(ast).span(ast);
        self.annotations.insert(
            annotation,
            (annotation, scopes!("meta.type.function.return.ts")),
        );
    }

    pub(super) fn assertion(&mut self, node: TsTypeAssertion) {
        let ast = self.ast;
        let start = node.span(ast).start;
        if let Some(end) = self.index.before(node.expression(ast).span(ast).start) {
            let angle = scopes!("meta.brace.angle.ts");
            self.plan.add(
                Span::new(self.indentation(start), end.end()),
                scopes!("cast.expr.ts"),
            );
            self.name(Span::new(start, start + 1), angle);
            self.name(end.span(), angle);
        }
    }

    pub(super) fn predicate(&mut self, node: TsTypePredicate) {
        let ast = self.ast;
        let parameter = node.parameter_name(ast).span(ast);
        if node.asserts(ast) {
            let start = node.span(ast).start;
            self.name(
                Span::new(start, start + 7),
                scopes!("keyword.operator.type.asserts.ts"),
            );
        }
        self.name(parameter, scopes!("variable.parameter.ts"));
        if let Some(ty) = node.type_annotation(ast) {
            let span = ty.span(ast);
            // The predicate type belongs to the surrounding return scope.
            self.annotations.insert(span, (span, scopes!()));
            if let Some(is) = self
                .index
                .after(parameter.end)
                .filter(|t| t.tag() == TokenTag::Is)
            {
                self.name(is.span(), scopes!("keyword.operator.expression.is.ts"));
            }
        }
    }

    pub(super) fn type_query(&mut self, node: TsTypeQuery) {
        let ast = self.ast;
        if let TsTypeQueryExprNameData::TsTypeName(name) =
            ast.ts_type_query_expr_name_data(node.expr_name(ast))
            && let TsTypeNameData::TsQualifiedName(path) = ast.ts_type_name_data(name)
        {
            self.value_path(path);
        }
    }

    fn value_path(&mut self, path: TsQualifiedName) {
        let ast = self.ast;
        self.name(
            path.right(ast).span(ast),
            scopes!("variable.other.property.ts"),
        );
        let mut left = path.left(ast);
        while let TsQualifiedNameLeftData::TsQualifiedName(prefix) =
            ast.ts_qualified_name_left_data(left)
        {
            self.name(
                prefix.right(ast).span(ast),
                scopes!("variable.other.object.property.ts"),
            );
            left = prefix.left(ast);
        }
        if !matches!(
            ast.ts_qualified_name_left_data(left),
            TsQualifiedNameLeftData::ThisExpression(_)
        ) {
            self.name(left.span(ast), scopes!("variable.other.object.ts"));
        }
    }

    pub(super) fn import_type(&mut self, node: TsImportType) {
        let ast = self.ast;
        let start = node.span(ast).start;
        let keyword = Span::new(start, start + 6);
        let query = self
            .index
            .before(start)
            .is_some_and(|t| t.tag() == TokenTag::Typeof);
        if query {
            self.name(
                keyword,
                scopes!(
                    "meta.function-call.ts",
                    "keyword.operator.expression.import.ts"
                ),
            );
        } else {
            self.name(keyword, scopes!("keyword.operator.expression.import.ts"));
            let end = node
                .options(ast)
                .map_or(node.source(ast).span(ast).end, |options| {
                    options.span(ast).end
                });
            if let (Some(open), Some(close)) =
                (self.index.after(keyword.end), self.index.after(end))
                && close.tag() == TokenTag::RightParen
            {
                self.plan.add(
                    Span::new(open.start(), close.end()),
                    scopes!("meta.type.paren.cover.ts"),
                );
            }
        }
        if let Some(qualifier) = node.qualifier(ast) {
            if !query
                && let Some(dot) = self
                    .index
                    .before(qualifier.span(ast).start)
                    .filter(|t| t.tag() == TokenTag::Dot)
            {
                self.name(dot.span(), scopes!());
            }
            match ast.ts_import_type_qualifier_data(qualifier) {
                TsImportTypeQualifierData::IdentifierName(name) => self.name(
                    name.span(ast),
                    if query {
                        scopes!("variable.other.property.ts")
                    } else {
                        scopes!("entity.name.type.ts")
                    },
                ),
                TsImportTypeQualifierData::TsQualifiedName(path) if query => self.value_path(path),
                TsImportTypeQualifierData::TsQualifiedName(path) => {
                    self.module_path(path, scopes!("entity.name.type.ts"))
                }
            }
        }
    }
}
