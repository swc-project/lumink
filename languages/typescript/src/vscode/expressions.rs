use swc_next_ecma_ast::{Expr, ExprData, GetSpan, ObjectPropertyKindData, PropertyKind, Span};
use swc_next_ecma_parser::TokenTag;

use super::{Collector, scopes};
impl Collector<'_, '_> {
    pub(super) fn object_property(&mut self, property: swc_next_ecma_ast::ObjectProperty) {
        let ast = self.ast;
        let span = property.span(ast);
        let key = property.key(ast).span(ast);
        if property.method(ast) || property.kind(ast) != PropertyKind::Init {
            self.method_header(span, key, property.computed(ast), false);
            return;
        }
        let end = self.tail(span.end, &[TokenTag::Comma, TokenTag::RightBrace]);
        self.plan
            .add(Span::new(span.start, end), scopes!("meta.object.member.ts"));
        if property.shorthand(ast) {
            self.name(key, scopes!("variable.other.readwrite.ts"));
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
                let function = matches!(
                    ast.expr_data(property.value(ast)),
                    ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)
                );
                self.name(
                    key,
                    if function {
                        scopes!("entity.name.function.ts")
                    } else {
                        scopes!()
                    },
                );
            }
        }
    }

    pub(super) fn member(&mut self, member: swc_next_ecma_ast::MemberExpression) {
        let ast = self.ast;
        if member.computed(ast) {
            let property = member.property(ast).span(ast);
            if let (Some(left), Some(right)) = (
                self.index.before(property.start),
                self.index.after(property.end),
            ) {
                self.plan.after_prefix(
                    Span::new(left.span().start, right.span().end),
                    scopes!("meta.array.literal.ts"),
                );
            }
            return;
        }
        let property = member.property(ast).span(ast);
        let text = &ast.source()[property.start as usize..property.end as usize];
        let object = ast.expr_data(member.object(ast));
        let receiver = match object {
            ExprData::IdentifierReference(name) => {
                Some((name.span(ast), ast.get_utf8(name.name(ast))))
            }
            _ => None,
        };
        if self.last_name != Some(property) {
            let scopes = match text {
                "constructor" | "length" | "prototype" | "__proto__" => {
                    scopes!("support.variable.property.ts")
                }
                "EPSILON" | "MAX_SAFE_INTEGER" | "MAX_VALUE" | "MIN_SAFE_INTEGER" | "MIN_VALUE"
                | "NEGATIVE_INFINITY" | "POSITIVE_INFINITY" => scopes!("support.constant.ts"),
                "exports" | "id" | "filename" | "loaded" | "parent" | "children"
                    if matches!(receiver, Some((_, "module"))) =>
                {
                    scopes!("support.type.object.module.ts")
                }
                _ if uppercase(text) => scopes!("variable.other.constant.property.ts"),
                _ => scopes!("variable.other.property.ts"),
            };
            self.name(property, scopes);
        }
        if let Some((span, value)) = receiver {
            let scopes = match value {
                "module" | "exports" => scopes!("support.type.object.module.ts"),
                "arguments" => scopes!("variable.language.arguments.ts"),
                "Promise" => scopes!("support.class.promise.ts"),
                _ if text == "prototype" => scopes!("support.class.ts"),
                _ if member_gap(ast.source(), span.end, property.start)
                    .iter()
                    .any(|byte| matches!(byte, b'\r' | b'\n')) =>
                {
                    scopes!("variable.other.readwrite.ts")
                }
                _ if uppercase(value) => scopes!("variable.other.constant.object.ts"),
                _ => scopes!("variable.other.object.ts"),
            };
            self.name(span, scopes);
        } else if let ExprData::MemberExpression(object) = object
            && !object.computed(ast)
        {
            let span = object.property(ast).span(ast);
            let name = &ast.source()[span.start as usize..span.end as usize];
            self.name(
                span,
                if name == "prototype" {
                    scopes!("support.variable.property.ts")
                } else if uppercase(name) {
                    scopes!("variable.other.constant.object.property.ts")
                } else {
                    scopes!("variable.other.object.property.ts")
                },
            );
        }
    }

    fn call_target(&mut self, callee: Expr) {
        let ast = self.ast;
        let mut member = match ast.expr_data(callee) {
            ExprData::IdentifierReference(name) => {
                let span = name.span(ast);
                let scopes = if ast.get_utf8(name.name(ast)) == "Promise" {
                    scopes!("support.class.promise.ts")
                } else {
                    scopes!("entity.name.function.ts")
                };
                self.name(span, scopes);
                self.plan.add(span, scopes!("meta.function-call.ts"));
                return;
            }
            ExprData::MemberExpression(member) if !member.computed(ast) => member,
            _ => return,
        };
        let name = member.property(ast).span(ast);
        self.name(name, scopes!("entity.name.function.ts"));
        // Only the final dotted path belongs to the call. In a().b().c()
        // each member starts a fresh scope after the preceding argument list.
        let mut target = member.span(ast);
        loop {
            let object = member.object(ast);
            let property = member.property(ast).span(ast);
            let next = match ast.expr_data(object) {
                ExprData::IdentifierReference(_)
                | ExprData::ThisExpression(_)
                | ExprData::Super(_) => None,
                ExprData::MemberExpression(prefix) if !prefix.computed(ast) => Some(prefix),
                _ => break,
            };
            if member_gap(ast.source(), object.span(ast).end, property.start)
                .iter()
                .any(|byte| matches!(byte, b'\n' | b'\r' | b'/'))
            {
                break;
            }
            let Some(prefix) = next else {
                self.plan.add(target, scopes!("meta.function-call.ts"));
                return;
            };
            member = prefix;
        }
        target.start = self
            .index
            .before(name.start)
            .map_or(name.start, |token| token.start());
        self.plan
            .after_prefix(target, scopes!("meta.function-call.ts"));
    }

    pub(super) fn object(&mut self, node: swc_next_ecma_ast::ObjectExpression) {
        let ast = self.ast;

        self.plan
            .add(node.span(ast), scopes!("meta.objectliteral.ts"));
        for index in node.properties(ast).iter().rev() {
            if let ObjectPropertyKindData::SpreadElement(spread) =
                ast.object_property_kind_data(ast.get_node_in_sub_range(index))
            {
                let span = spread.span(ast);
                let end = self.tail(span.end, &[TokenTag::Comma, TokenTag::RightBrace]);
                self.plan
                    .after_prefix(Span::new(span.start, end), scopes!("meta.object.member.ts"));
            }
        }
    }
    pub(super) fn call(&mut self, node: swc_next_ecma_ast::CallExpression) {
        let ast = self.ast;

        let callee = node.callee(ast);
        self.call_target(callee);
        if node.optional(ast)
            && let Some(operator) = self
                .index
                .after(callee.span(ast).end)
                .filter(|t| t.tag() == TokenTag::OptionalChaining)
        {
            self.name(
                operator.span(),
                scopes!("meta.function-call.ts", "punctuation.accessor.optional.ts"),
            );
        }
        if let ExprData::MemberExpression(member) = ast.expr_data(callee)
            && !member.computed(ast)
            && let ExprData::NewExpression(constructor) = ast.expr_data(member.object(ast))
        {
            self.plan.after_prefix(
                Span::new(constructor.span(ast).end, node.span(ast).end),
                scopes!("new.expr.ts"),
            );
        }
    }
    pub(super) fn constructor(&mut self, node: swc_next_ecma_ast::NewExpression) {
        let ast = self.ast;

        let span = node.span(ast);
        self.plan.add(span, scopes!("new.expr.ts"));
        if ast.source()[span.start as usize..span.end as usize].ends_with(')') {
            self.call_target(node.callee(ast));
        }
    }
}

fn member_gap(source: &str, end: u32, start: u32) -> &[u8] {
    // A single byte between a receiver and its property is the dot.
    if start.saturating_sub(end) <= 1 {
        return &[];
    }
    &source.as_bytes()[end as usize..start as usize]
}

pub(super) fn uppercase(text: &str) -> bool {
    text.chars().next().is_some_and(char::is_uppercase)
        && text
            .chars()
            .all(|ch| ch.is_uppercase() || ch.is_ascii_digit() || matches!(ch, '_' | '$'))
}
