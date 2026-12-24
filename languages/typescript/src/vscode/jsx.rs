//! Structural JSX tags, attributes and expression contexts.
use super::{Collector, scopes};
use swc_next_ecma_ast::{GetSpan, JsxElementName, NodeKindData, Span};

impl Collector<'_, '_> {
    pub(super) fn jsx(&mut self, node: NodeKindData) {
        use NodeKindData as N;
        let ast = self.ast;
        match node {
            N::JsxElement(node) => {
                let opening = node.opening_element(ast);
                let context = if opening.name(ast).span(ast).end + 1 == opening.span(ast).end {
                    scopes!("meta.tag.without-attributes.ts")
                } else {
                    scopes!("meta.tag.ts")
                };
                self.plan.add(node.span(ast), context);
                if let Some(closing) = node.closing_element(ast) {
                    self.plan.after_prefix(
                        Span::new(
                            node.opening_element(ast).span(ast).end,
                            closing.span(ast).start,
                        ),
                        scopes!("meta.jsx.children.ts"),
                    );
                }
            }
            N::JsxFragment(node) => {
                let opening = node.opening_fragment(ast).span(ast);
                let closing = node.closing_fragment(ast).span(ast);
                self.plan
                    .add(node.span(ast), scopes!("meta.tag.without-attributes.ts"));
                self.plan.add(
                    Span::new(opening.end, closing.start),
                    scopes!("meta.jsx.children.ts"),
                );
                self.jsx_delimiters(opening, false, false);
                self.jsx_delimiters(closing, true, false);
            }
            N::JsxOpeningElement(node) => {
                self.jsx_tag(
                    node.span(ast),
                    node.name(ast),
                    false,
                    node.self_closing(ast),
                );
            }
            N::JsxClosingElement(node) => {
                self.jsx_tag(node.span(ast), node.name(ast), true, false);
            }
            N::JsxAttribute(node) => {
                let attribute = node.name(ast);
                let name = attribute.span(ast);
                if attribute.is_jsx_namespaced_name(ast)
                    && let Some(offset) =
                        ast.source()[name.start as usize..name.end as usize].find(':')
                {
                    let colon = name.start + offset as u32;
                    self.name(
                        Span::new(name.start, colon),
                        scopes!("entity.other.attribute-name.namespace.ts"),
                    );
                    self.name(
                        Span::new(colon, colon + 1),
                        scopes!("punctuation.separator.namespace.ts"),
                    );
                    self.name(
                        Span::new(colon + 1, name.end),
                        scopes!("entity.other.attribute-name.ts"),
                    );
                } else {
                    self.name(name, scopes!("entity.other.attribute-name.ts"));
                }
                self.jsx_string = node.value(ast).map(|value| value.span(ast)).filter(|span| {
                    matches!(
                        ast.source().as_bytes().get(span.start as usize),
                        Some(b'"' | b'\'')
                    )
                });
            }
            N::JsxExpressionContainer(node) => self.jsx_expression(node.span(ast)),
            N::JsxSpreadAttribute(node) => self.jsx_expression(node.span(ast)),
            N::JsxSpreadChild(node) => self.jsx_expression(node.span(ast)),
            N::JsxText(node) => crate::jsx::entities(ast.source(), node.span(ast), |span| {
                entity(&mut self.plan, span)
            }),
            _ => {}
        }
    }

    fn jsx_expression(&mut self, span: Span) {
        self.name(
            Span::new(span.start, span.start + 1),
            scopes!("punctuation.section.embedded.begin.ts"),
        );
        if span.end > span.start + 1
            && self.ast.source().as_bytes().get(span.end as usize - 1) == Some(&b'}')
        {
            self.name(
                Span::new(span.end - 1, span.end),
                scopes!("punctuation.section.embedded.end.ts"),
            );
            self.plan.add(
                Span::new(span.start + 1, span.end - 1),
                scopes!("meta.embedded.expression.ts"),
            );
        }
    }

    fn jsx_delimiters(&mut self, span: Span, closing: bool, self_closing: bool) {
        let prefix = if closing { 2 } else { 1 };
        let begin = scopes!("punctuation.definition.tag.begin.ts");
        self.name(Span::new(span.start, span.start + prefix), begin);
        for offset in 0..prefix {
            self.name(
                Span::new(span.start + offset, span.start + offset + 1),
                begin,
            );
        }
        let suffix = if self_closing { 2 } else { 1 };
        if span.end >= suffix
            && self.ast.source().as_bytes().get(span.end as usize - 1) == Some(&b'>')
        {
            let end = scopes!("punctuation.definition.tag.end.ts");
            self.name(Span::new(span.end - suffix, span.end), end);
            for offset in 0..suffix {
                self.name(Span::new(span.end - offset - 1, span.end - offset), end);
            }
        }
    }

    fn jsx_tag(&mut self, span: Span, tag: JsxElementName, closing: bool, self_closing: bool) {
        self.jsx_delimiters(span, closing, self_closing);
        let ast = self.ast;
        let name = tag.span(ast);
        let text = &ast.source()[name.start as usize..name.end as usize];
        if tag.is_jsx_namespaced_name(ast)
            && let Some(colon) = text.find(':')
        {
            let colon = name.start + colon as u32;
            self.plan.add(
                Span::new(name.start, colon),
                scopes!("entity.name.tag.namespace.ts"),
            );
            self.plan.add(
                Span::new(colon, colon + 1),
                scopes!("punctuation.separator.namespace.ts"),
            );
            self.name(Span::new(colon, colon + 1), scopes!());
            self.plan.add(
                Span::new(colon + 1, name.end),
                tag_name(&ast.source()[colon as usize + 1..name.end as usize]),
            );
        } else {
            // TextMate owns a dotted component name as one leaf, including dots.
            self.plan.add(name, tag_name(text));
            if tag.is_jsx_member_expression(ast) {
                for (offset, _) in text.match_indices('.') {
                    let start = name.start + offset as u32;
                    self.name(Span::new(start, start + 1), scopes!());
                }
            }
        }
        let suffix = if self_closing { 2 } else { 1 };
        if !closing && name.end < span.end.saturating_sub(suffix) {
            self.plan.add(
                Span::new(name.end, span.end - suffix),
                scopes!("meta.tag.attributes.ts"),
            );
        }
    }
}

fn tag_name(text: &str) -> super::Scopes {
    if text
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    {
        scopes!("entity.name.tag.ts")
    } else {
        scopes!("entity.name.tag.ts", "support.class.component.ts")
    }
}

pub(super) fn entity(plan: &mut super::Plan, span: Span) {
    plan.add(span, scopes!("constant.character.entity.ts"));
    plan.add(
        Span::new(span.start, span.start + 1),
        scopes!("punctuation.definition.entity.ts"),
    );
    plan.add(
        Span::new(span.end - 1, span.end),
        scopes!("punctuation.definition.entity.ts"),
    );
}
