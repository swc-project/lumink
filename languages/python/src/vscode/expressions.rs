//! Expression ownership, call chains, and collection separators.

use super::Projection;
use super::lexical;
use ruff_python_ast::Expr;
use ruff_python_ast::token::TokenKind;
use ruff_python_ast::visitor::Visitor;
use ruff_text_size::{Ranged, TextRange, TextSize};

impl Projection<'_> {
    pub(super) fn arguments(&mut self, span: TextRange, inheritance: bool) {
        self.argument_group(span.start(), span, inheritance);
    }

    // Chained calls share one arguments scope from the first opening
    // parenthesis through the last call's matching closing parenthesis.
    fn argument_group(&mut self, start: TextSize, last: TextRange, inheritance: bool) {
        let span = TextRange::new(start, last.end());
        let Some(open) = self.index.top_level(span).next() else {
            return;
        };
        if open.kind() != TokenKind::Lpar {
            return;
        }
        let close = self.index.closing(last, TokenKind::Rpar);
        let end = close.map_or(span.end(), |token| token.start());
        let interior = TextRange::new(open.end(), end.max(open.end()));
        if inheritance {
            self.layer(span, &["meta.class.inheritance.python"]);
        } else {
            self.layer(interior, &["meta.function-call.arguments.python"]);
        }
        self.leaf(
            open.range(),
            if inheritance {
                &["punctuation.definition.inheritance.begin.python"]
            } else {
                &["punctuation.definition.arguments.begin.python"]
            },
        );
        if let Some(close) = close {
            self.leaf(
                close.range(),
                if inheritance {
                    &["punctuation.definition.inheritance.end.python"]
                } else {
                    &["punctuation.definition.arguments.end.python"]
                },
            );
        }
        self.argument_separators(interior, inheritance);
    }

    pub(super) fn argument_separators(&mut self, interior: TextRange, inheritance: bool) {
        for token in self.index.top_level(interior) {
            let scopes = match token.kind() {
                TokenKind::Comma => {
                    if inheritance {
                        &["punctuation.separator.inheritance.python"]
                    } else {
                        &["punctuation.separator.arguments.python"]
                    }
                }
                TokenKind::Star | TokenKind::DoubleStar => {
                    if self.index.before(token.start()).is_some_and(|previous| {
                        matches!(previous.kind(), TokenKind::Lpar | TokenKind::Comma)
                    }) {
                        &["keyword.operator.unpacking.arguments.python"]
                    } else {
                        continue;
                    }
                }
                TokenKind::Rpar => &["punctuation.definition.arguments.end.python"],
                TokenKind::Lpar => &["punctuation.definition.arguments.begin.python"],
                _ => continue,
            };
            self.leaves.entry(token.range()).or_insert(scopes);
        }
    }

    pub(super) fn attribute(&mut self, attr: &ruff_python_ast::ExprAttribute, end: TextSize) {
        if !self.projected.insert(attr.range()) {
            return;
        }
        let Some(dot) = self
            .index
            .before(attr.attr.start())
            .filter(|token| token.kind() == TokenKind::Dot)
        else {
            return;
        };
        self.layer(
            TextRange::new(dot.start(), end),
            &["meta.member.access.python"],
        );
        self.leaf(dot.range(), &["punctuation.separator.period.python"]);
        self.leaf(
            attr.attr.range(),
            if self.inheritance {
                &["entity.other.inherited-class.python"]
            } else {
                lexical::member(attr.attr.as_str())
            },
        );
    }

    pub(super) fn call(&mut self, call: &ruff_python_ast::ExprCall) {
        self.call_target(&call.func, call.end());
        self.arguments(call.arguments.range(), false);
        self.keyword_arguments(call);
    }

    pub(super) fn call_target(&mut self, target: &Expr, end: TextSize) {
        match target {
            Expr::Name(name) => {
                self.layer(
                    TextRange::new(name.start(), end),
                    &["meta.function-call.python"],
                );
                self.leaf(
                    name.range(),
                    lexical::callable(
                        name.id.as_str(),
                        false,
                        if self.inheritance {
                            &["entity.other.inherited-class.python"]
                        } else {
                            &["meta.function-call.generic.python"]
                        },
                    ),
                );
            }
            Expr::Attribute(attr) => {
                self.attribute(attr, end);
                self.layer(
                    TextRange::new(attr.attr.start(), end),
                    &["meta.function-call.python"],
                );
                self.leaves.insert(
                    attr.attr.range(),
                    lexical::callable(
                        attr.attr.as_str(),
                        true,
                        if self.inheritance {
                            &["entity.other.inherited-class.python"]
                        } else {
                            &["meta.function-call.generic.python"]
                        },
                    ),
                );
            }
            _ => {}
        }
    }

    pub(super) fn keyword_arguments(&mut self, call: &ruff_python_ast::ExprCall) {
        for keyword in &call.arguments.keywords {
            if let Some(name) = &keyword.arg {
                self.leaf(name.range(), &["variable.parameter.function-call.python"]);
            }
        }
    }

    pub(super) fn call_chain(&mut self, outer: &ruff_python_ast::ExprCall) {
        let mut calls = vec![outer];
        let mut inner = outer;
        while let Expr::Call(call) = inner.func.as_ref() {
            calls.push(call);
            inner = call;
        }
        self.call_target(&inner.func, outer.end());
        self.argument_group(inner.arguments.start(), outer.arguments.range(), false);
        self.visit_expr(&inner.func);
        let previous = self.inheritance;
        self.inheritance = false;
        for call in calls.into_iter().rev() {
            let span = call.arguments.range();
            if span.len() >= TextSize::new(2) {
                self.argument_separators(
                    TextRange::new(
                        span.start() + TextSize::new(1),
                        span.end() - TextSize::new(1),
                    ),
                    false,
                );
            }
            self.keyword_arguments(call);
            for argument in &call.arguments.args {
                self.visit_expr(argument);
            }
            for keyword in &call.arguments.keywords {
                self.visit_expr(&keyword.value);
            }
        }
        self.inheritance = previous;
    }

    pub(super) fn dict_colons(&mut self, span: TextRange) {
        if span.is_empty() {
            return;
        }
        let start = span.start() + TextSize::new(1);
        let end = span.end() - TextSize::new(u32::from(self.text(span).ends_with('}')));
        for token in self.index.top_level(TextRange::new(start.min(end), end)) {
            if token.kind() == TokenKind::Colon {
                self.leaves
                    .entry(token.range())
                    .or_insert(&["punctuation.separator.dict.python"]);
            }
        }
    }
}
