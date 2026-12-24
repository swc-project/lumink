//! AST nodes provide the enclosing TextMate scopes. Parser tokens preserve
//! the original spelling and boundaries of the leaves.

mod bindings;
mod comments;
mod expressions;
mod jsx;
mod lexical;
mod plan;
mod regexp;
mod statements;
mod structure;
mod types;

use std::collections::HashMap;

use lumink_core::{InvalidOutput, VscodeSyntax};
use swc_next_ecma_ast::{
    Ast, ExprData, FunctionType, GetSpan, NodeKindData, Span, SubRange, TemplateElement,
    TsLiteralData,
};
use swc_next_ecma_parser::{Token, TokenTag};

use crate::collect::{SyntaxCollector, TokenCursor, TokenProjection};
use crate::input::Profile;
use crate::token_index::{TokenFacts, TokenIndex};
use crate::walk::Pass;
use plan::{Plan, Scopes};
use scope_ids::scopes;

lumink_scope_macros::scope_catalog! {
    crate::vscode;
    profiles crate::vscode::plan::ScopeSet {
        typescript,
        tsx: ".ts" => ".tsx",
        javascript: ".ts" => ".js",
        jsx: ".ts" => ".js.jsx",
    }
}

impl<'a, 'ast> Collector<'a, 'ast> {
    pub(super) fn new(ast: &'a Ast<'ast>, tokens: &'a [Token], profile: Profile) -> Self {
        let index = TokenIndex::new(tokens);
        let mut plan = Plan::new(profile);
        plan.add(
            Span::new(0, ast.source().len() as u32),
            scopes!("source.ts"),
        );
        Self {
            ast,
            leaves: index.facts(),
            last_name: None,
            index,
            plan,
            annotations: HashMap::new(),
            exports: HashMap::new(),
            jsx_string: None,
            this_params: Vec::new(),
            patterns: Vec::new(),
            default_class: None,
        }
    }
}

impl<'a, 'ast> SyntaxCollector for Collector<'a, 'ast> {
    type Projection = Projection<'a, 'ast>;

    fn lexical_literals(&mut self, tokens: &[Token]) {
        for &token in tokens {
            let span = token.span();
            match token.tag() {
                TokenTag::StringLiteral => {
                    lexical::string(&mut self.plan, self.ast.source(), span, false)
                }
                TokenTag::NoSubstitutionTemplate
                | TokenTag::TemplateHead
                | TokenTag::TemplateMiddle
                | TokenTag::TemplateTail => {
                    self.plan.add(span, scopes!("string.template.ts"));
                    self.plan.quasi(self.ast.source(), span);
                }
                TokenTag::RegexLiteral => self.plan.add(span, scopes!("string.regexp.ts")),
                _ => {}
            }
        }
    }

    fn into_projection(self) -> Self::Projection {
        // Drop the neighbor-token index and AST-only annotation/export tables.
        Projection {
            ast: self.ast,
            plan: self.plan,
            leaves: self.leaves.finish(),
        }
    }
}

pub(super) struct Projection<'a, 'ast> {
    ast: &'a Ast<'ast>,
    plan: Plan,
    leaves: Vec<Option<Scopes>>,
}

impl TokenProjection for Projection<'_, '_> {
    type Output = Result<VscodeSyntax, InvalidOutput>;

    fn begin_tokens(&mut self) {
        self.plan.begin_tokens();
    }

    fn comment(&mut self, span: Span) {
        self.plan.comment(self.ast.source(), span);
    }

    fn tokens(&mut self, cursor: &mut TokenCursor<'_, impl FnMut(Token) -> bool>) {
        while let Some((index, token, _)) = cursor.next(self) {
            match lexical::classify(token.tag()) {
                lexical::Role::Plain(scopes) => {
                    self.plan
                        .token(token.span(), self.leaves[index].unwrap_or(scopes));
                }
                lexical::Role::LogicalAssignment => {
                    lexical::logical_assignment(&mut self.plan, token.span())
                }
                lexical::Role::Number => {
                    lexical::number(&mut self.plan, self.ast.source(), token, self.leaves[index]);
                }
            }
        }
    }

    fn finish(self) -> Self::Output {
        self.plan.finish(self.ast)
    }
}

pub(super) struct Collector<'a, 'ast> {
    ast: &'a Ast<'ast>,
    index: TokenIndex<'a>,
    plan: Plan,
    leaves: TokenFacts<'a, Scopes>,
    last_name: Option<Span>,
    annotations: HashMap<Span, (Span, Scopes)>,
    exports: HashMap<Span, Span>,
    jsx_string: Option<Span>,
    this_params: Vec<Span>,
    patterns: Vec<(Span, Scopes)>,
    default_class: Option<Span>,
}

impl Collector<'_, '_> {
    fn name(&mut self, span: Span, scopes: Scopes) {
        // A containing construct can specialize a leaf before its node is
        // visited: a call target before a member, or a parameter before a name.
        self.leaves.or_insert(span, scopes);
        self.last_name = Some(span);
    }

    fn brackets(&mut self, span: Span, scope: Scopes, open: Scopes, close: Scopes) {
        self.plan.add(span, scope);
        if span.start < span.end {
            self.name(Span::new(span.start, span.start + 1), open);
            self.name(Span::new(span.end - 1, span.end), close);
        }
    }

    fn tail(&self, end: u32, tags: &[TokenTag]) -> u32 {
        // With no trivia before a delimiter, its start is already the end
        // of the current span, regardless of whether the tag matches.
        if matches!(self.index, TokenIndex::Ordered(_))
            && matches!(
                self.ast.source().as_bytes().get(end as usize),
                Some(b',' | b';' | b')' | b'}' | b'=')
            )
        {
            return end;
        }
        self.index
            .after(end)
            .filter(|next| tags.contains(&next.tag()))
            .map_or(end, |next| next.span().start)
    }

    fn inline_tail(&self, end: u32, tags: &[TokenTag]) -> u32 {
        let next = self.tail(end, tags);
        if next == end
            || self
                .ast
                .source()
                .as_bytes()
                .get(end as usize..next as usize)
                .is_some_and(|gap| !gap.iter().any(|byte| matches!(byte, b'\n' | b'\r')))
        {
            next
        } else {
            end
        }
    }

    fn function(&mut self, function: swc_next_ecma_ast::Function) {
        let ast = self.ast;
        let span = function.span(ast);
        let text = &ast.source()[span.start as usize..span.end as usize];
        // Method function nodes are projected by their containing property.
        if text.starts_with("function") || text.starts_with("async") {
            let scopes = match function.function_type(ast) {
                FunctionType::FunctionDeclaration => scopes!("meta.function.ts"),
                FunctionType::FunctionExpression => scopes!("meta.function.expression.ts"),
            };
            self.plan.add(self.exported(span), scopes);
            if function.generator(ast) {
                let start = if function.r#async(ast) {
                    self.index.after(span.start + 5).map(|token| token.end())
                } else {
                    Some(span.start + 8)
                };
                if let Some(end) = start {
                    self.generator_star(end);
                }
            }
        }
        if let Some(name) = function.id(ast) {
            self.name(
                name.span(ast),
                scopes!("meta.definition.function.ts", "entity.name.function.ts"),
            );
        }
        if let Some(annotation) = function.return_type(ast) {
            let annotation_span = annotation.span(ast);
            self.annotations.insert(
                annotation_span,
                (
                    Span::new(
                        function.params(ast).span(ast).end,
                        function.body(ast).span(ast).start,
                    ),
                    scopes!("meta.return.type.ts"),
                ),
            );
        }
    }

    // SWC visits a typed this parameter before FormalParameters. Open the
    // parameter list after the type parameters, before this annotation.
    fn this_parameter(&mut self, params: swc_next_ecma_ast::FormalParameters) {
        let span = params.span(self.ast);
        if self.ast.source().as_bytes().get(span.start as usize) == Some(&b'(') {
            self.this_params.push(span);
            self.plan.after_prefix(span, scopes!("meta.parameters.ts"));
        }
    }

    fn parameters(&mut self, parameters: swc_next_ecma_ast::FormalParameters) {
        let span = parameters.span(self.ast);
        if self.ast.source().as_bytes().get(span.start as usize) == Some(&b'(') {
            if self.this_params.last() == Some(&span) {
                self.this_params.pop();
            } else {
                self.plan.add(span, scopes!("meta.parameters.ts"));
            }
            self.name(
                Span::new(span.start, span.start + 1),
                scopes!("punctuation.definition.parameters.begin.ts"),
            );
            self.name(
                Span::new(span.end - 1, span.end),
                scopes!("punctuation.definition.parameters.end.ts"),
            );
        }
        for index in parameters.items(self.ast).iter() {
            let parameter = self.ast.get_node_in_sub_range(index);
            if let Some(comma) = self
                .index
                .after(parameter.span(self.ast).end)
                .filter(|token| token.tag() == TokenTag::Comma)
            {
                self.name(comma.span(), scopes!("punctuation.separator.parameter.ts"));
            }
        }
    }

    fn template(&mut self, span: Span, quasis: SubRange<TemplateElement>) {
        let ast = self.ast;
        self.plan.add(span, scopes!("string.template.ts"));
        self.plan.add(
            Span::new(span.start, span.start + 1),
            scopes!("punctuation.definition.string.template.begin.ts"),
        );
        self.plan.after_prefix(
            Span::new(span.end - 1, span.end),
            scopes!("punctuation.definition.string.template.end.ts"),
        );
        // SWC visits all quasis before the expressions. Save the boundaries
        // right to left so each expression opens before its first child.
        let mut quasis = quasis
            .iter()
            .rev()
            .map(|i| ast.get_node_in_sub_range(i).span(ast));
        let Some(mut next) = quasis.next() else {
            return;
        };
        for quasi in quasis {
            self.plan.quasi(ast.source(), next);
            let (start, end) = (quasi.end, next.start);
            self.plan.after_prefix(
                Span::new(end - 1, end),
                scopes!("punctuation.definition.template-expression.end.ts"),
            );
            self.plan.after_prefix(
                Span::new(start + 2, end - 1),
                scopes!("meta.embedded.line.ts"),
            );
            self.plan.after_prefix(
                Span::new(start, start + 2),
                scopes!("punctuation.definition.template-expression.begin.ts"),
            );
            self.plan.after_prefix(
                Span::new(start, end),
                scopes!("meta.template.expression.ts"),
            );
            next = quasi;
        }
        self.plan.quasi(ast.source(), next);
    }
}

impl Pass for Collector<'_, '_> {
    fn enter(&mut self, node: NodeKindData) {
        use NodeKindData as N;
        let ast = self.ast;
        match node {
            N::Program(program) => {
                if let Some(node) = program.hashbang(ast) {
                    let span = node.span(ast);
                    self.plan.add(span, scopes!("comment.line.shebang.ts"));
                    self.plan.add(
                        Span::new(span.start, span.start + 2),
                        scopes!("punctuation.definition.comment.ts"),
                    );
                }
            }
            N::JsxElement(_)
            | N::JsxOpeningElement(_)
            | N::JsxClosingElement(_)
            | N::JsxAttribute(_)
            | N::JsxExpressionContainer(_)
            | N::JsxText(_)
            | N::JsxFragment(_)
            | N::JsxSpreadAttribute(_)
            | N::JsxSpreadChild(_) => self.jsx(node),
            N::ExportNamedDeclaration(node) => self.export(node),
            N::ExportDefaultDeclaration(node) => {
                if let swc_next_ecma_ast::ExportDefaultDeclarationKindData::Class(_) =
                    ast.export_default_declaration_kind_data(node.declaration(ast))
                {
                    self.default_class = Some(self.statement(node.span(ast)));
                    if let Some(token) = self
                        .index
                        .after(node.span(ast).start + 6)
                        .filter(|t| t.tag() == TokenTag::Default)
                    {
                        self.name(token.span(), scopes!("keyword.control.default.ts"));
                    }
                } else {
                    self.default_export(node.span(ast));
                }
            }
            N::TsExportAssignment(node) => self.default_export(node.span(ast)),
            N::ExportAllDeclaration(node) => {
                self.export_all(node.span(ast));
                if let Some(name) = node.exported(ast) {
                    self.name(name.span(ast), scopes!("variable.other.readwrite.alias.ts"));
                }
            }
            N::ImportDeclaration(node) => self.import(node),
            N::ImportAttribute(node) => {
                if let Some(key) = node.key(ast).as_identifier_name(ast) {
                    self.name(key.span(ast), scopes!("meta.object-literal.key.ts"));
                }
            }
            N::ImportExpression(node) => {
                let start = node.span(ast).start;
                self.name(
                    Span::new(start, start + 6),
                    scopes!("meta.function-call.ts", "entity.name.function.ts"),
                );
            }
            N::MetaProperty(node) => {
                let meta = node.meta(ast);
                if ast.get_utf8(meta.name(ast)) == "import" {
                    self.name(
                        node.property(ast).span(ast),
                        scopes!("support.variable.property.importmeta.ts"),
                    );
                }
            }
            N::LabelIdentifier(node) => self.name(node.span(ast), scopes!("entity.name.label.ts")),
            N::LabeledStatement(node) => {
                if let Some(colon) = self
                    .index
                    .after(node.label(ast).span(ast).end)
                    .filter(|t| t.tag() == TokenTag::Colon)
                {
                    self.name(colon.span(), scopes!("punctuation.separator.label.ts"));
                }
            }
            N::BinaryExpression(node)
                if node.operator(ast) == swc_next_ecma_ast::BinaryOperator::Instanceof =>
            {
                if let ExprData::IdentifierReference(name) = ast.expr_data(node.right(ast)) {
                    self.name(name.span(ast), scopes!("entity.name.type.ts"));
                }
            }
            N::BinaryExpression(node)
                if node.operator(ast) == swc_next_ecma_ast::BinaryOperator::In =>
            {
                if let ExprData::PrivateIdentifier(name) = ast.expr_data(node.left(ast)) {
                    self.name(name.span(ast), scopes!("variable.other.property.ts"));
                }
            }
            N::AssignmentExpression(node) => self.assignment(node),
            N::TsImportEqualsDeclaration(node) => self.import_alias(node),
            N::TsModuleDeclaration(node) => self.namespace(node),
            N::TsModuleBlock(node) => self.plan.add(node.span(ast), scopes!("meta.block.ts")),
            N::TsEnumDeclaration(node) => self.enumeration(node),
            N::TsEnumMember(node) => self.name(
                node.id(ast).span(ast),
                scopes!("variable.other.enummember.ts"),
            ),
            N::SwitchStatement(node) => self.switch(node),
            N::SwitchCase(node) => self.switch_case(node),
            N::ConditionalExpression(node) => {
                if let Some(colon) = self
                    .index
                    .before(node.alternate(ast).span(ast).start)
                    .filter(|t| t.tag() == TokenTag::Colon)
                {
                    self.name(colon.span(), scopes!("keyword.operator.ternary.ts"));
                }
            }
            N::ForOfStatement(node) => self.for_of(node),
            N::YieldExpression(node) if node.delegate(ast) => {
                self.generator_star(node.span(ast).start + 5)
            }
            N::Function(node) => {
                self.function(node);
                if node.this_param(ast).is_some() {
                    self.this_parameter(node.params(ast));
                }
            }
            N::TsFunction(node) => {
                self.declared_function(node);
                if node.this_param(ast).is_some() {
                    self.this_parameter(node.params(ast));
                }
            }
            N::ArrowFunctionExpression(node) => self.arrow(node),
            N::Class(node) => self.class(node),
            N::TsInterfaceHeritage(node) => self.heritage(node.expression(ast)),
            N::TsClassImplements(node) => self.heritage(node.expression(ast)),
            N::TsInterfaceDeclaration(node) => self.interface(node),
            N::TsTypeAliasDeclaration(node) => self.type_alias(node),
            N::MethodDefinition(node) => self.method(node),
            N::TsMethodDefinition(node) => self.declared_method(node),
            N::TsMethodSignature(node) => {
                self.method_signature(node);
                if node.this_param(ast).is_some() {
                    self.this_parameter(node.params(ast));
                }
            }
            N::TsCallSignatureDeclaration(node) => {
                self.call_signature(node.span(ast), node.return_type(ast));
                if node.this_param(ast).is_some() {
                    self.this_parameter(node.params(ast));
                }
            }
            N::TsConstructSignatureDeclaration(node) => {
                self.call_signature(node.span(ast), node.return_type(ast))
            }
            N::TsIndexSignature(node) => self.index_signature(node),
            N::TsMappedType(node) => self.mapped_type(node),
            N::PropertyDefinition(node) => {
                if node.definite(ast)
                    && let Some(mark) = self.index.after(node.key(ast).span(ast).end)
                {
                    self.name(
                        mark.span(),
                        scopes!("keyword.operator.definiteassignment.ts"),
                    );
                }
                self.field(
                    node.span(ast),
                    node.key(ast),
                    node.readonly(ast),
                    node.optional(ast),
                    node.type_annotation(ast),
                );
                self.field_modifiers(node);
            }
            N::Decorator(node) => {
                let span = node.span(ast);
                self.plan.add(span, scopes!("meta.decorator.ts"));
                self.name(
                    Span::new(span.start, span.start + 1),
                    scopes!("punctuation.decorator.ts"),
                );
            }
            N::TsPropertySignature(node) => self.field(
                node.span(ast),
                node.key(ast),
                node.readonly(ast),
                node.optional(ast),
                node.type_annotation(ast),
            ),
            N::TsTypeParameterDeclaration(node) => self.type_parameters(node.span(ast)),
            N::TsTypeParameterInstantiation(node) => self.type_parameters(node.span(ast)),
            N::TsTypeParameter(node) => {
                self.name(node.name(ast).span(ast), scopes!("entity.name.type.ts"))
            }
            N::TsTypeLiteral(node) => self
                .plan
                .add(node.span(ast), scopes!("meta.object.type.ts")),
            N::TsTupleType(node) => self.plan.add(node.span(ast), scopes!("meta.type.tuple.ts")),
            N::TsRestType(node) => self.rest(node.span(ast)),
            N::TsNamedTupleMember(node) => self.named_tuple(node),
            N::TsArrayType(node) => {
                self.plan.after_prefix(
                    Span::new(node.element_type(ast).span(ast).end, node.span(ast).end),
                    scopes!("meta.type.tuple.ts"),
                );
            }
            N::TsFunctionType(node) => {
                self.function_type(node);
                if node.this_param(ast).is_some() {
                    self.this_parameter(node.params(ast));
                }
            }
            N::TsParenthesizedType(node) => self
                .plan
                .add(node.span(ast), scopes!("meta.type.paren.cover.ts")),
            N::TsTypePredicate(node) => self.predicate(node),
            N::TsTypeQuery(node) => self.type_query(node),
            N::TsImportType(node) => self.import_type(node),
            N::TsConstructorType(node) => self.constructor_type(node),
            N::TsTypeAssertion(node) => self.assertion(node),
            N::TsInferType(node) => {
                let span = node.span(ast);
                self.plan.add(span, scopes!("meta.type.infer.ts"));
                self.name(
                    Span::new(span.start, span.start + 5),
                    scopes!("keyword.operator.expression.infer.ts"),
                );
            }
            N::TsConditionalType(node) => {
                if let Some(colon) = self
                    .index
                    .before(node.false_type(ast).span(ast).start)
                    .filter(|t| t.tag() == TokenTag::Colon)
                {
                    self.name(colon.span(), scopes!("keyword.operator.ternary.ts"));
                }
            }
            N::StaticBlock(node) => {
                let span = node.span(ast);
                if let Some(open) = self
                    .index
                    .after(span.start + 6)
                    .filter(|t| t.tag() == TokenTag::LeftBrace)
                {
                    self.plan
                        .add(Span::new(open.start(), span.end), scopes!("meta.block.ts"));
                }
            }
            N::TsUnionType(node) => self.type_operators(node.types(ast)),
            N::TsIntersectionType(node) => self.type_operators(node.types(ast)),
            N::FunctionBody(node) => self.plan.add(node.span(ast), scopes!("meta.block.ts")),
            N::BlockStatement(node) => self.plan.add(node.span(ast), scopes!("meta.block.ts")),
            N::FormalParameters(node) => self.parameters(node),
            N::FormalParameter(node) => self.parameter(node),
            N::TsThisParameter(node) => self.this_name(node.span(ast)),
            N::FormalParameterRest(node) => {
                self.rest(node.span(ast));
                self.parameter_pattern(
                    node.argument(ast),
                    node.span(ast).start,
                    scopes!("variable.parameter.ts"),
                );
            }
            N::ObjectPattern(node) => {
                let span = node.span(ast);
                if self.binding_scope(span).is_some() {
                    self.pattern_delimiters(
                        span,
                        scopes!("punctuation.definition.binding-pattern.object.ts"),
                    );
                } else {
                    self.plan.add(span, scopes!("meta.objectliteral.ts"));
                }
            }
            N::ArrayPattern(node) => self.pattern_delimiters(
                node.span(ast),
                scopes!("punctuation.definition.binding-pattern.array.ts"),
            ),
            N::BindingProperty(node) => self.binding_property(node),
            N::BindingRestElement(node) => self.rest(node.span(ast)),
            N::VariableDeclaration(node) => self.variable_declaration(node),
            N::VariableDeclarator(node) => self.declarator(node),
            N::ObjectExpression(node) => self.object(node),
            N::ObjectProperty(node) => self.object_property(node),
            N::ArrayExpression(node) => {
                let span = node.span(ast);
                self.plan.add(
                    Span::new(self.indentation(span.start), span.end),
                    scopes!("meta.array.literal.ts"),
                );
            }
            N::MemberExpression(node) => self.member(node),
            N::CallExpression(node) => self.call(node),
            N::NewExpression(node) => self.constructor(node),
            N::StringLiteral(node) => {
                let span = node.span(ast);
                lexical::string(
                    &mut self.plan,
                    ast.source(),
                    span,
                    self.jsx_string == Some(span),
                );
            }
            N::RegExpLiteral(node) => self.regexp(node.span(ast)),
            N::TemplateLiteral(node) => self.template(node.span(ast), node.quasis(ast)),
            N::TsTemplateLiteralType(node) => self.template(node.span(ast), node.quasis(ast)),
            N::TsIndexedAccessType(node) => self.plan.after_prefix(
                Span::new(node.object_type(ast).span(ast).end, node.span(ast).end),
                scopes!("meta.type.tuple.ts"),
            ),
            N::TsTypeAnnotation(node) => {
                let span = node.span(ast);
                self.annotation(span, self.annotations.get(&span).copied());
            }
            N::TsTypeReference(node) => self.type_name(node.type_name(ast)),
            N::IdentifierReference(node) => {
                let span = node.span(ast);
                if self.last_name == Some(span) {
                    return;
                }
                let scopes = match ast.get_utf8(node.name(ast)) {
                    "undefined" => scopes!("constant.language.undefined.ts"),
                    "arguments" => scopes!("variable.language.arguments.ts"),
                    "Infinity" => scopes!("constant.language.infinity.ts"),
                    "module" | "exports" => scopes!("support.type.object.module.ts"),
                    name if expressions::uppercase(name) => scopes!("variable.other.constant.ts"),
                    _ => scopes!("variable.other.readwrite.ts"),
                };
                self.name(span, scopes);
            }
            N::BindingIdentifier(node) => {
                let span = node.span(ast);
                if self.last_name == Some(span) {
                    return;
                }
                let scope = self
                    .binding_scope(span)
                    .unwrap_or(scopes!("variable.other.readwrite.ts"));
                self.name(span, scope)
            }
            N::TsAnyKeyword(node) => {
                self.name(node.span(ast), scopes!("support.type.primitive.ts"))
            }
            N::TsBigIntKeyword(node) => {
                self.name(node.span(ast), scopes!("support.type.primitive.ts"))
            }
            N::TsBooleanKeyword(node) => {
                self.name(node.span(ast), scopes!("support.type.primitive.ts"))
            }
            N::TsIntrinsicKeyword(node) => {
                self.name(node.span(ast), scopes!("support.type.primitive.ts"))
            }
            N::TsNeverKeyword(node) => {
                self.name(node.span(ast), scopes!("support.type.primitive.ts"))
            }
            N::TsNumberKeyword(node) => {
                self.name(node.span(ast), scopes!("support.type.primitive.ts"))
            }
            N::TsObjectKeyword(node) => {
                self.name(node.span(ast), scopes!("support.type.builtin.ts"))
            }
            N::TsStringKeyword(node) => {
                self.name(node.span(ast), scopes!("support.type.primitive.ts"))
            }
            N::TsSymbolKeyword(node) => {
                self.name(node.span(ast), scopes!("support.type.primitive.ts"))
            }
            N::TsUndefinedKeyword(node) => {
                self.name(node.span(ast), scopes!("support.type.builtin.ts"))
            }
            N::TsNullKeyword(node) => self.name(node.span(ast), scopes!("support.type.builtin.ts")),
            N::TsThisType(node) => self.name(node.span(ast), scopes!("support.type.builtin.ts")),
            N::TsLiteralType(node) => {
                if let TsLiteralData::BooleanLiteral(literal) =
                    ast.ts_literal_data(node.literal(ast))
                {
                    self.name(literal.span(ast), scopes!("support.type.builtin.ts"));
                }
            }
            N::TsUnknownKeyword(node) => {
                self.name(node.span(ast), scopes!("support.type.primitive.ts"))
            }
            N::TsVoidKeyword(node) => {
                self.name(node.span(ast), scopes!("support.type.primitive.ts"))
            }
            _ => {}
        }
    }
}
