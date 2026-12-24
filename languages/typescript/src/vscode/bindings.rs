use swc_next_ecma_ast::{
    BindingPatternData, BindingProperty, ExprData, FormalParameter, FormalParameterPattern,
    FormalParameterPatternData, GetSpan, Span, TsTypeData, VariableKind,
};
use swc_next_ecma_parser::TokenTag;

use super::{Collector, Scopes, scopes};

impl Collector<'_, '_> {
    pub(super) fn variable_declaration(
        &mut self,
        declaration: swc_next_ecma_ast::VariableDeclaration,
    ) {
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
        } else {
            span.end = self.tail(span.end, &[TokenTag::Of, TokenTag::In]);
        }
        self.plan.add(span, scopes!("meta.var.expr.ts"));
        // Queue destructuring patterns in visit order. A default initializer
        // may itself contain functions and nested declarations.
        self.retire_patterns(span.start);
        let first = self.patterns.len();
        for index in declaration.declarators(ast).iter() {
            let declarator = ast.get_node_in_sub_range(index);
            let id = declarator.id(ast);
            let simple = matches!(
                ast.binding_pattern_data(id),
                BindingPatternData::BindingIdentifier(_)
            );
            let function = simple
                && declarator.init(ast).is_some_and(|init| {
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
                scopes!("meta.definition.variable.ts", "entity.name.function.ts")
            } else if constant {
                scopes!("meta.definition.variable.ts", "variable.other.constant.ts")
            } else {
                scopes!("meta.definition.variable.ts", "variable.other.readwrite.ts")
            };
            if simple {
                self.name(id.span(ast), scopes);
            } else {
                self.patterns.push((id.span(ast), scopes));
            }
        }
        self.patterns[first..].reverse();
    }

    pub(super) fn declarator(&mut self, declarator: swc_next_ecma_ast::VariableDeclarator) {
        let ast = self.ast;
        let id = declarator.id(ast);
        let scope = match ast.binding_pattern_data(id) {
            BindingPatternData::BindingIdentifier(_) => scopes!("meta.var-single-variable.expr.ts"),
            BindingPatternData::ObjectPattern(_) => {
                scopes!("meta.object-binding-pattern-variable.ts")
            }
            BindingPatternData::ArrayPattern(_) => {
                scopes!("meta.array-binding-pattern-variable.ts")
            }
            _ => return,
        };
        let end = declarator
            .init(ast)
            .and_then(|init| self.index.before(init.span(ast).start))
            .filter(|token| token.tag() == TokenTag::Assign)
            .map_or_else(
                || {
                    self.tail(
                        declarator.span(ast).end,
                        &[
                            TokenTag::Comma,
                            TokenTag::Semicolon,
                            TokenTag::Of,
                            TokenTag::In,
                        ],
                    )
                },
                |token| token.span().start,
            );
        self.plan.add(Span::new(id.span(ast).start, end), scope);
        if declarator.definite(ast)
            && let Some(mark) = self.index.after(id.span(ast).end)
        {
            self.name(
                mark.span(),
                scopes!("keyword.operator.definiteassignment.ts"),
            );
        }
    }

    // Bindings arrive in source order, so only binding sites need to
    // retire completed patterns, including patterns with no names.
    fn retire_patterns(&mut self, start: u32) {
        while self
            .patterns
            .last()
            .is_some_and(|(outer, _)| outer.end <= start)
        {
            self.patterns.pop();
        }
    }

    pub(super) fn binding_scope(&mut self, span: Span) -> Option<Scopes> {
        self.retire_patterns(span.start);
        self.patterns
            .last()
            .filter(|(outer, _)| outer.start <= span.start && span.end <= outer.end)
            .map(|&(_, scope)| scope)
    }

    pub(super) fn assignment(&mut self, node: swc_next_ecma_ast::AssignmentExpression) {
        use swc_next_ecma_ast::{AssignmentTargetData, SimpleAssignmentTargetData};
        let ast = self.ast;
        let start = node.right(ast).span(ast).start;
        if ast.source().as_bytes().get(start as usize) == Some(&b'{') {
            self.plan.after_prefix(
                Span::new(self.indentation(start), start),
                scopes!("meta.objectliteral.ts"),
            );
        }
        if !matches!(
            ast.expr_data(node.right(ast)),
            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)
        ) {
            return;
        }
        if let AssignmentTargetData::SimpleAssignmentTarget(left) =
            ast.assignment_target_data(node.left(ast))
        {
            let name = match ast.simple_assignment_target_data(left) {
                SimpleAssignmentTargetData::IdentifierReference(name) => name.span(ast),
                SimpleAssignmentTargetData::MemberExpression(member) if !member.computed(ast) => {
                    member.property(ast).span(ast)
                }
                _ => return,
            };
            self.name(name, scopes!("entity.name.function.ts"));
        }
    }

    pub(super) fn parameter(&mut self, parameter: FormalParameter) {
        let ast = self.ast;
        let pattern = parameter.pattern(ast);
        let function = parameter.type_annotation(ast).is_some_and(|annotation| {
            matches!(
                ast.ts_type_data(annotation.type_annotation(ast)),
                TsTypeData::TsFunctionType(_)
            )
        });
        let scope = if function {
            scopes!("entity.name.function.ts")
        } else {
            scopes!("variable.parameter.ts")
        };
        self.parameter_pattern(pattern, pattern.span(ast).start, scope);
        if parameter.optional(ast) {
            self.optional(pattern.span(ast).end);
        }
    }

    pub(super) fn parameter_pattern(
        &mut self,
        pattern: FormalParameterPattern,
        start: u32,
        name: Scopes,
    ) {
        let ast = self.ast;
        let span = pattern.span(ast);
        let scope = match ast.formal_parameter_pattern_data(pattern) {
            FormalParameterPatternData::BindingIdentifier(_) => return self.name(span, name),
            FormalParameterPatternData::ObjectPattern(_) => {
                scopes!("meta.parameter.object-binding-pattern.ts")
            }
            // TextMate spells this scope without the second e.
            FormalParameterPatternData::ArrayPattern(_) => {
                scopes!("meta.paramter.array-binding-pattern.ts")
            }
        };
        self.plan
            .add(Span::new(self.indentation(start), span.end), scope);
        self.retire_patterns(start);
        self.patterns.push((span, scopes!("variable.parameter.ts")));
    }

    pub(super) fn this_name(&mut self, span: Span) {
        self.name(
            Span::new(span.start, span.start + 4),
            scopes!("variable.parameter.ts", "variable.language.this.ts"),
        );
        if let Some(token) = self
            .index
            .after(span.end)
            .filter(|token| token.tag() == TokenTag::Comma)
        {
            self.name(token.span(), scopes!("punctuation.separator.parameter.ts"));
        }
    }

    pub(super) fn rest(&mut self, span: Span) {
        self.name(
            Span::new(span.start, span.start + 3),
            scopes!("keyword.operator.rest.ts"),
        );
    }

    pub(super) fn pattern_delimiters(&mut self, span: Span, scope: Scopes) {
        if span.start < span.end {
            self.name(Span::new(span.start, span.start + 1), scope);
            self.name(Span::new(span.end - 1, span.end), scope);
        }
    }

    pub(super) fn binding_property(&mut self, property: BindingProperty) {
        let ast = self.ast;
        let span = property.span(ast);
        let assignment = self.binding_scope(span).is_none();
        if assignment {
            let end = self.tail(span.end, &[TokenTag::Comma, TokenTag::RightBrace]);
            self.plan
                .add(Span::new(span.start, end), scopes!("meta.object.member.ts"));
        }
        if property.shorthand(ast) {
            return;
        }
        if let Some(colon) = self
            .index
            .before(property.value(ast).span(ast).start)
            .filter(|t| t.tag() == TokenTag::Colon)
        {
            if assignment {
                self.plan.add(
                    Span::new(span.start, colon.end()),
                    scopes!("meta.object-literal.key.ts"),
                );
            } else {
                if let Some(key) = property.key(ast).as_identifier_name(ast) {
                    self.name(key.span(ast), scopes!("variable.object.property.ts"));
                }
                self.name(colon.span(), scopes!("punctuation.destructuring.ts"));
            }
        }
    }
}
