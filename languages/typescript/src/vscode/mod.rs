//! Native projection of a measured subset of VS Code's TypeScript grammar.
//!
//! AST nodes supply structural parent scopes; original parser tokens supply
//! lexical leaves. This module does not interpret or execute a TextMate grammar.

// Resolve language-specific names in constant evaluation. Collection retains
// static scope slices rather than allocating/replacing strings for each token.
macro_rules! renamed_scope {
    ($name:literal, $old:literal, $new:literal) => {{
        const LENGTH: usize = $crate::vscode::plan::renamed_len($name, $old, $new);
        const BYTES: [u8; LENGTH] = $crate::vscode::plan::rename::<LENGTH>($name, $old, $new);
        const TEXT: &str = match std::str::from_utf8(&BYTES) {
            Ok(text) => text,
            Err(_) => panic!("invalid static scope"),
        };
        TEXT
    }};
}

macro_rules! scopes {
    ($($name:literal),* $(,)?) => {
        &$crate::vscode::plan::ScopeSet {
            typescript: &[$($name),*],
            tsx: &[$(renamed_scope!($name, ".ts", ".tsx")),*],
            javascript: &[$(renamed_scope!($name, ".ts", ".js")),*],
            jsx: &[$(renamed_scope!($name, ".ts", ".js.jsx")),*],
            jsonc: &[$(renamed_scope!($name, ".json", ".json.comments")),*],
        }
    };
}

pub(crate) mod json;
mod jsx;
mod lexical;
mod plan;
mod structure;
mod token_index;

use std::collections::HashMap;

use crate::walk::Pass;

use lumink_core::{InvalidOutput, VscodeSyntax};
use swc_next_ecma_ast::{
    Ast, BindingPatternData, Expr, ExprData, FormalParameterPatternData, FunctionType, GetSpan,
    NodeKindData, Span, SubRange, TemplateElement, TsLiteralData, TsTypeName, TsTypeNameData,
    VariableKind,
};
use swc_next_ecma_parser::{Token, TokenTag};

use crate::collect::{SyntaxCollector, TokenProjection};
use crate::input::{Profile, SourceMap};
use plan::{Plan, Scopes};
use token_index::TokenIndex;

impl<'a, 'ast> Collector<'a, 'ast> {
    pub(super) fn new(
        ast: &'a Ast<'ast>,
        tokens: &'a [Token],
        profile: Profile,
        map: SourceMap,
    ) -> Self {
        let mut plan = Plan::new(profile, map);
        plan.add(
            Span::new(0, ast.source().len() as u32),
            scopes!("source.ts"),
        );
        Self {
            ast,
            index: TokenIndex::new(tokens),
            plan,
            leaves: HashMap::new(),
            annotations: HashMap::new(),
            exports: HashMap::new(),
            jsx_string: None,
            this_params: Vec::new(),
        }
    }
}

impl<'a, 'ast> SyntaxCollector for Collector<'a, 'ast> {
    type Projection = Projection<'a, 'ast>;

    fn into_projection(self) -> Self::Projection {
        // Drop the neighbor-token index and AST-only annotation/export tables.
        Projection {
            ast: self.ast,
            plan: self.plan,
            leaves: self.leaves,
        }
    }
}

pub(super) struct Projection<'a, 'ast> {
    ast: &'a Ast<'ast>,
    plan: Plan,
    leaves: HashMap<Span, Scopes>,
}

impl TokenProjection for Projection<'_, '_> {
    type Output = Result<VscodeSyntax, InvalidOutput>;

    fn begin_tokens(&mut self) {
        let source = self.ast.source();
        for comment in self.ast.comments() {
            let span = comment.span;
            let text = &source[span.start as usize..span.end as usize];
            let block = text.starts_with("/*");
            let documentation = text.starts_with("/**") && !text.starts_with("/**/");
            let scope = if documentation {
                scopes!("comment.block.documentation.ts")
            } else if block {
                scopes!("comment.block.ts")
            } else {
                scopes!("comment.line.double-slash.ts")
            };
            self.plan.add(span, scope);
            let opening = if documentation { 3 } else { 2 };
            self.plan.add(
                Span::new(span.start, (span.start + opening).min(span.end)),
                scopes!("punctuation.definition.comment.ts"),
            );
            if block && text.ends_with("*/") {
                self.plan.add(
                    Span::new(span.end - 2, span.end),
                    scopes!("punctuation.definition.comment.ts"),
                );
            }
            if !block {
                let start = source[..span.start as usize]
                    .rfind(['\n', '\r'])
                    .map_or(0, |index| index + 1);
                if source[start..span.start as usize]
                    .bytes()
                    .all(|byte| matches!(byte, b' ' | b'\t'))
                {
                    self.plan.add(
                        Span::new(start as u32, span.start),
                        scopes!("punctuation.whitespace.comment.leading.ts"),
                    );
                }
            }
        }
    }

    fn token(&mut self, token: Token, _: bool) {
        let span = token.span();
        let scopes = self.leaves.get(&span).copied().unwrap_or_else(|| {
            lexical::classify(
                token.tag(),
                &self.ast.source()[span.start as usize..span.end as usize],
            )
        });
        self.plan.add(span, scopes);
    }

    fn finish(self) -> Self::Output {
        self.plan.finish(self.ast.source())
    }
}

pub(super) struct Collector<'a, 'ast> {
    ast: &'a Ast<'ast>,
    index: TokenIndex<'a>,
    plan: Plan,
    leaves: HashMap<Span, Scopes>,
    annotations: HashMap<Span, (Span, Scopes)>,
    exports: HashMap<Span, Span>,
    jsx_string: Option<Span>,
    this_params: Vec<Span>,
}

impl Collector<'_, '_> {
    fn name(&mut self, span: Span, scopes: Scopes) {
        // A containing construct can specialize a leaf before its node is
        // visited: a call target before a member, or a parameter before a name.
        self.leaves.entry(span).or_insert(scopes);
    }

    fn brackets(&mut self, span: Span, scope: Scopes, open: Scopes, close: Scopes) {
        self.plan.add(span, scope);
        if span.start < span.end {
            self.name(Span::new(span.start, span.start + 1), open);
            self.name(Span::new(span.end - 1, span.end), close);
        }
    }

    fn tail(&self, end: u32, tags: &[TokenTag]) -> u32 {
        self.index
            .after(end)
            .filter(|next| tags.contains(&next.tag()))
            .map_or(end, |next| next.span().start)
    }

    fn annotation(&mut self, span: Span, context: Option<(Span, Scopes)>) {
        let (context, scopes) = context.unwrap_or_else(|| {
            let end = self.tail(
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
        self.plan.add(context, scopes);
        if self.ast.source().as_bytes().get(span.start as usize) == Some(&b':') {
            self.name(
                Span::new(span.start, span.start + 1),
                scopes!("keyword.operator.type.annotation.ts"),
            );
        }
    }

    fn variable_declaration(&mut self, declaration: swc_next_ecma_ast::VariableDeclaration) {
        let ast = self.ast;
        let constant = matches!(
            declaration.kind(ast),
            VariableKind::Const | VariableKind::Using | VariableKind::AwaitUsing
        );
        if matches!(
            declaration.kind(ast),
            VariableKind::Using | VariableKind::AwaitUsing
        ) && let Some(first) = declaration.declarators(ast).iter().next()
            && let Some(keyword) = self
                .index
                .before(ast.get_node_in_sub_range(first).span(ast).start)
        {
            self.name(keyword.span(), scopes!("storage.type.ts"));
        }
        let mut span = self.exported(declaration.span(ast));
        if ast
            .source()
            .as_bytes()
            .get(span.end.saturating_sub(1) as usize)
            == Some(&b';')
        {
            span.end -= 1;
        }
        self.plan.add(span, scopes!("meta.var.expr.ts"));
        for index in declaration.declarators(ast).iter() {
            let declarator = ast.get_node_in_sub_range(index);
            let BindingPatternData::BindingIdentifier(name) =
                ast.binding_pattern_data(declarator.id(ast))
            else {
                continue;
            };
            let function = declarator.init(ast).is_some_and(|init| {
                matches!(
                    ast.expr_data(init),
                    ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)
                )
            });
            let scopes = if function && constant {
                scopes!(
                    "meta.definition.variable.ts",
                    "variable.other.constant.ts",
                    "entity.name.function.ts"
                )
            } else if function {
                scopes!(
                    "meta.definition.variable.ts",
                    "variable.other.readwrite.ts",
                    "entity.name.function.ts"
                )
            } else if constant {
                scopes!("meta.definition.variable.ts", "variable.other.constant.ts")
            } else {
                scopes!("meta.definition.variable.ts", "variable.other.readwrite.ts")
            };
            let end = declarator
                .init(ast)
                .and_then(|init| self.index.before(init.span(ast).start))
                .filter(|token| token.tag() == TokenTag::Assign)
                .map_or_else(
                    || {
                        self.tail(
                            declarator.span(ast).end,
                            &[TokenTag::Comma, TokenTag::Semicolon],
                        )
                    },
                    |token| token.span().start,
                );
            self.plan.add(
                Span::new(name.span(ast).start, end),
                scopes!("meta.var-single-variable.expr.ts"),
            );
            self.name(name.span(ast), scopes);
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

    // SWC visits a typed this parameter before FormalParameters. Register
    // the parent scope here and skip it when FormalParameters arrives.
    fn this_parameter(&mut self, params: swc_next_ecma_ast::FormalParameters) {
        let span = params.span(self.ast);
        if self.ast.source().as_bytes().get(span.start as usize) == Some(&b'(') {
            self.this_params.push(span);
            self.plan.add(span, scopes!("meta.parameters.ts"));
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

    fn object_property(&mut self, property: swc_next_ecma_ast::ObjectProperty) {
        let ast = self.ast;
        let span = property.span(ast);
        let end = self.tail(span.end, &[TokenTag::Comma, TokenTag::RightBrace]);
        self.plan
            .add(Span::new(span.start, end), scopes!("meta.object.member.ts"));
        let key = property.key(ast).span(ast);
        if property.shorthand(ast) {
            self.name(key, scopes!("variable.other.readwrite.ts"));
            return;
        }
        if property.method(ast) {
            self.name(key, scopes!("entity.name.function.ts"));
            return;
        }
        let colon = self
            .index
            .before(property.value(ast).span(ast).start)
            .filter(|token| token.tag() == TokenTag::Colon);
        if let Some(colon) = colon {
            self.plan.add(
                Span::new(span.start, colon.span().end),
                scopes!("meta.object-literal.key.ts"),
            );
            self.name(colon.span(), scopes!("punctuation.separator.key-value.ts"));
            if property.computed(ast) {
                let left = self.index.before(key.start);
                let right = self.index.after(key.end);
                if let (Some(left), Some(right)) = (left, right) {
                    self.plan.add(
                        Span::new(left.span().start, right.span().end),
                        scopes!("meta.array.literal.ts"),
                    );
                }
            } else if property.key(ast).as_identifier_name(ast).is_some() {
                self.name(key, scopes!());
            }
        }
    }

    fn member(&mut self, member: swc_next_ecma_ast::MemberExpression) {
        let ast = self.ast;
        if member.computed(ast) {
            let property = member.property(ast).span(ast);
            if let (Some(left), Some(right)) = (
                self.index.before(property.start),
                self.index.after(property.end),
            ) {
                self.plan.add(
                    Span::new(left.span().start, right.span().end),
                    scopes!("meta.element.access.ts"),
                );
            }
            return;
        }
        let property = member.property(ast).span(ast);
        let constant = uppercase(&ast.source()[property.start as usize..property.end as usize]);
        self.name(
            property,
            if constant {
                scopes!("variable.other.constant.property.ts")
            } else {
                scopes!("variable.other.property.ts")
            },
        );
        match ast.expr_data(member.object(ast)) {
            ExprData::IdentifierReference(name) => {
                let constant = uppercase(ast.get_utf8(name.name(ast)));
                self.name(
                    name.span(ast),
                    if constant {
                        scopes!("variable.other.constant.object.ts")
                    } else {
                        scopes!("variable.other.object.ts")
                    },
                );
            }
            ExprData::MemberExpression(object) if !object.computed(ast) => {
                let span = object.property(ast).span(ast);
                let constant = uppercase(&ast.source()[span.start as usize..span.end as usize]);
                self.name(
                    span,
                    if constant {
                        scopes!("variable.other.constant.object.property.ts")
                    } else {
                        scopes!("variable.other.object.property.ts")
                    },
                );
            }
            _ => {}
        }
    }

    fn call(&mut self, call: swc_next_ecma_ast::CallExpression) {
        let ast = self.ast;
        let callee = call.callee(ast);
        self.plan
            .add(callee.span(ast), scopes!("meta.function-call.ts"));
        self.expression_name(callee, scopes!("entity.name.function.ts"));
    }

    fn expression_name(&mut self, expression: Expr, scopes: Scopes) {
        let ast = self.ast;
        let span = match ast.expr_data(expression) {
            ExprData::IdentifierReference(name) => name.span(ast),
            ExprData::MemberExpression(member) if !member.computed(ast) => {
                member.property(ast).span(ast)
            }
            _ => return,
        };
        self.name(span, scopes);
    }

    fn type_name(&mut self, name: TsTypeName) {
        if let TsTypeNameData::IdentifierReference(name) = self.ast.ts_type_name_data(name) {
            self.name(name.span(self.ast), scopes!("entity.name.type.ts"));
        }
    }

    fn template(&mut self, span: Span, quasis: SubRange<TemplateElement>) {
        let ast = self.ast;
        self.plan.add(span, scopes!("string.template.ts"));
        self.plan.add(
            Span::new(span.start, span.start + 1),
            scopes!("punctuation.definition.string.template.begin.ts"),
        );
        self.plan.add(
            Span::new(span.end - 1, span.end),
            scopes!("punctuation.definition.string.template.end.ts"),
        );
        let mut previous = None;
        for index in quasis.iter() {
            let quasi = ast.get_node_in_sub_range(index).span(ast);
            lexical::escapes(&mut self.plan, ast.source(), quasi);
            if let Some(start) = previous {
                self.plan.add(
                    Span::new(start, quasi.start),
                    scopes!("meta.template.expression.ts"),
                );
                self.plan.add(
                    Span::new(start, start + 2),
                    scopes!("punctuation.definition.template-expression.begin.ts"),
                );
                self.plan.add(
                    Span::new(start + 2, quasi.start - 1),
                    scopes!("meta.embedded.line.ts"),
                );
                self.plan.add(
                    Span::new(quasi.start - 1, quasi.start),
                    scopes!("punctuation.definition.template-expression.end.ts"),
                );
            }
            previous = Some(quasi.end);
        }
    }
}

fn uppercase(text: &str) -> bool {
    text.chars().next().is_some_and(char::is_uppercase)
        && text
            .chars()
            .all(|ch| ch.is_uppercase() || ch.is_ascii_digit() || matches!(ch, '_' | '$'))
}

impl Pass for Collector<'_, '_> {
    fn enter(&mut self, node: NodeKindData) {
        use NodeKindData as N;
        let ast = self.ast;
        match node {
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
            N::ImportDeclaration(node) => self.import(node),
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
                self.call_signature(node);
                if node.this_param(ast).is_some() {
                    self.this_parameter(node.params(ast));
                }
            }
            N::PropertyDefinition(node) => {
                self.field(
                    node.span(ast),
                    node.key(ast),
                    node.readonly(ast),
                    node.optional(ast),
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
            N::TsNamedTupleMember(node) => self.named_tuple(node),
            N::TsArrayType(node) => {
                self.plan.add(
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
            N::TsUnionType(node) => self.type_operators(node.types(ast)),
            N::TsIntersectionType(node) => self.type_operators(node.types(ast)),
            N::FunctionBody(node) => self.plan.add(node.span(ast), scopes!("meta.block.ts")),
            N::BlockStatement(node) => self.plan.add(node.span(ast), scopes!("meta.block.ts")),
            N::FormalParameters(node) => self.parameters(node),
            N::FormalParameter(node) => {
                if let FormalParameterPatternData::BindingIdentifier(name) =
                    ast.formal_parameter_pattern_data(node.pattern(ast))
                {
                    self.name(name.span(ast), scopes!("variable.parameter.ts"));
                }
            }
            N::FormalParameterRest(node) => {
                if let FormalParameterPatternData::BindingIdentifier(name) =
                    ast.formal_parameter_pattern_data(node.argument(ast))
                {
                    self.name(name.span(ast), scopes!("variable.parameter.ts"));
                }
            }
            N::VariableDeclaration(node) => self.variable_declaration(node),
            N::ObjectExpression(node) => self
                .plan
                .add(node.span(ast), scopes!("meta.objectliteral.ts")),
            N::ObjectProperty(node) => self.object_property(node),
            N::ArrayExpression(node) => self
                .plan
                .add(node.span(ast), scopes!("meta.array.literal.ts")),
            N::MemberExpression(node) => self.member(node),
            N::CallExpression(node) => self.call(node),
            N::StringLiteral(node) => {
                let span = node.span(ast);
                lexical::string(&mut self.plan, ast.source(), span);
                if self.jsx_string == Some(span) {
                    self.jsx_entities(span);
                }
            }
            N::TemplateLiteral(node) => self.template(node.span(ast), node.quasis(ast)),
            N::TsTemplateLiteralType(node) => self.template(node.span(ast), node.quasis(ast)),
            N::TsIndexedAccessType(node) => self.plan.add(
                Span::new(node.object_type(ast).span(ast).end, node.span(ast).end),
                scopes!("meta.type.tuple.ts"),
            ),
            N::TsTypeAnnotation(node) => {
                let span = node.span(ast);
                self.annotation(span, self.annotations.get(&span).copied());
            }
            N::TsTypeReference(node) => self.type_name(node.type_name(ast)),
            N::IdentifierReference(node) => {
                let scopes = if uppercase(ast.get_utf8(node.name(ast))) {
                    scopes!("variable.other.constant.ts")
                } else {
                    scopes!("variable.other.readwrite.ts")
                };
                self.name(node.span(ast), scopes);
            }
            N::BindingIdentifier(node) => {
                self.name(node.span(ast), scopes!("variable.other.readwrite.ts"))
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
