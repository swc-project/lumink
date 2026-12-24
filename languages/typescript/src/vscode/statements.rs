use swc_next_ecma_ast::{
    Expr, ExprData, ForOfStatement, GetSpan, Span, SwitchCase, SwitchStatement, TsEnumDeclaration,
    TsImportEqualsDeclaration, TsModuleDeclaration, TsModuleNameData, TsModuleReferenceData,
    TsQualifiedName, TsQualifiedNameLeftData, TsTypeNameData,
};
use swc_next_ecma_parser::TokenTag;

use super::{Collector, plan::Scopes, scopes};

impl Collector<'_, '_> {
    fn next_as(&mut self, end: u32, tag: TokenTag, scopes: Scopes) {
        if let Some(token) = self.index.after(end).filter(|t| t.tag() == tag) {
            self.name(token.span(), scopes);
        }
    }

    pub(super) fn generator_star(&mut self, end: u32) {
        self.next_as(
            end,
            TokenTag::Star,
            scopes!("keyword.generator.asterisk.ts"),
        );
    }

    pub(super) fn switch(&mut self, node: SwitchStatement) {
        let span = node.span(self.ast);
        self.plan.add(span, scopes!("switch-statement.expr.ts"));
        let test = node.discriminant(self.ast).span(self.ast);
        if let Some(close) = self
            .index
            .after(test.end)
            .filter(|t| t.tag() == TokenTag::RightParen)
        {
            self.plan.add(
                Span::new(span.start, close.end()),
                scopes!("switch-expression.expr.ts"),
            );
            if let Some(open) = self
                .index
                .after(close.end())
                .filter(|t| t.tag() == TokenTag::LeftBrace)
            {
                // The closing brace ends the statement, outside the clause list.
                self.plan.after_prefix(
                    Span::new(open.start(), span.end.saturating_sub(1)),
                    scopes!("switch-block.expr.ts"),
                );
            }
        }
    }

    pub(super) fn switch_case(&mut self, node: SwitchCase) {
        let start = node.span(self.ast).start;
        let end = node
            .test(self.ast)
            .map_or(start + 7, |test| test.span(self.ast).end);
        if let Some(colon) = self.index.after(end).filter(|t| t.tag() == TokenTag::Colon) {
            self.plan.add(
                Span::new(start, colon.end()),
                scopes!("case-clause.expr.ts"),
            );
            self.name(
                colon.span(),
                scopes!("punctuation.definition.section.case-statement.ts"),
            );
        }
    }

    pub(super) fn for_of(&mut self, node: ForOfStatement) {
        if node.r#await(self.ast) {
            self.next_as(
                node.span(self.ast).start + 3,
                TokenTag::Await,
                scopes!("keyword.control.loop.ts"),
            );
        }
        self.next_as(
            node.left(self.ast).span(self.ast).end,
            TokenTag::Of,
            scopes!("keyword.operator.expression.of.ts"),
        );
    }

    pub(super) fn heritage(&mut self, mut base: Expr) {
        let ast = self.ast;
        let mut scopes = scopes!("entity.other.inherited-class.ts");
        while let ExprData::MemberExpression(member) = ast.expr_data(base) {
            if member.computed(ast) {
                return;
            }
            self.name(member.property(ast).span(ast), scopes);
            scopes = scopes!("entity.name.type.module.ts");
            base = member.object(ast);
        }
        if let ExprData::IdentifierReference(name) = ast.expr_data(base) {
            self.name(name.span(ast), scopes);
        }
    }

    pub(super) fn enumeration(&mut self, node: TsEnumDeclaration) {
        let ast = self.ast;
        let id = node.id(ast).span(ast);
        self.plan.add(
            self.exported(node.span(ast)),
            scopes!("meta.enum.declaration.ts"),
        );
        self.name(id, scopes!("entity.name.type.enum.ts"));
        if let Some(keyword) = self.index.before(id.start) {
            self.name(keyword.span(), scopes!("storage.type.enum.ts"));
            if node.is_const(ast)
                && let Some(modifier) = self.index.before(keyword.start())
            {
                self.name(modifier.span(), scopes!("storage.modifier.ts"));
            }
        }
    }

    pub(super) fn module_path(&mut self, name: TsQualifiedName, terminal: Scopes) {
        let ast = self.ast;
        let module = scopes!("entity.name.type.module.ts");
        self.name(name.right(ast).span(ast), terminal);
        let mut left = name.left(ast);
        while let TsQualifiedNameLeftData::TsQualifiedName(prefix) =
            ast.ts_qualified_name_left_data(left)
        {
            self.name(prefix.right(ast).span(ast), module);
            left = prefix.left(ast);
        }
        self.name(left.span(ast), module);
    }

    pub(super) fn namespace(&mut self, node: TsModuleDeclaration) {
        let ast = self.ast;
        let name = node.id(ast);
        self.plan.add(
            self.statement(self.exported(node.span(ast))),
            scopes!("meta.namespace.declaration.ts"),
        );
        if let Some(keyword) = self.index.before(name.span(ast).start) {
            self.name(keyword.span(), scopes!("storage.type.namespace.ts"));
        }
        let module = scopes!("entity.name.type.module.ts");
        match ast.ts_module_name_data(name) {
            TsModuleNameData::BindingIdentifier(id) => self.name(id.span(ast), module),
            TsModuleNameData::TsQualifiedName(path) => self.module_path(path, module),
            TsModuleNameData::StringLiteral(_) => {}
        }
    }

    pub(super) fn import_alias(&mut self, node: TsImportEqualsDeclaration) {
        let ast = self.ast;
        let reference = node.module_reference(ast);
        let name = node.id(ast).span(ast);
        self.name(name, scopes!("variable.other.readwrite.alias.ts"));
        let scope = match ast.ts_module_reference_data(reference) {
            TsModuleReferenceData::TsTypeName(path) => {
                if let TsTypeNameData::TsQualifiedName(path) = ast.ts_type_name_data(path) {
                    self.module_path(path, scopes!("variable.other.readwrite.ts"));
                }
                scopes!("meta.import-equals.internal.ts")
            }
            TsModuleReferenceData::TsExternalModuleReference(value) => {
                let start = value.span(ast).start;
                self.name(
                    Span::new(start, start + 7),
                    scopes!("keyword.control.require.ts"),
                );
                scopes!("meta.import-equals.external.ts")
            }
        };
        self.plan
            .add(self.statement(self.exported(node.span(ast))), scope);
    }

    pub(super) fn default_export(&mut self, span: Span) {
        self.plan
            .after_prefix(self.statement(span), scopes!("meta.export.default.ts"));
        self.next_as(
            span.start + 6,
            TokenTag::Default,
            scopes!("keyword.control.default.ts"),
        );
    }

    pub(super) fn export_all(&mut self, span: Span) {
        self.plan
            .add(self.statement(span), scopes!("meta.export.ts"));
        self.next_as(
            span.start + 6,
            TokenTag::Star,
            scopes!("constant.language.import-export-all.ts"),
        );
    }
}
