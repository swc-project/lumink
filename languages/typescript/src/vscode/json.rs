//! JSON scopes over the shared recovering JavaScript expression AST and tokens.

use std::collections::HashSet;

use lumink_core::{InvalidOutput, VscodeSyntax};
use swc_next_ecma_ast::{Ast, GetSpan, NodeKindData, Span};
use swc_next_ecma_parser::{Token, TokenTag};

use super::{TokenIndex, plan::Plan};
use crate::collect::{SyntaxCollector, TokenProjection};
use crate::input::{Profile, SourceMap};
use crate::walk::Pass;

pub(crate) struct Collector<'a, 'ast> {
    ast: &'a Ast<'ast>,
    index: TokenIndex<'a>,
    projection: Projection<'a, 'ast>,
}

struct Container {
    span: Span,
    array: bool,
}

pub(crate) struct Projection<'a, 'ast> {
    ast: &'a Ast<'ast>,
    plan: Plan,
    keys: HashSet<Span>,
    containers: Vec<Container>,
    active: Vec<usize>,
    next: usize,
}

impl<'a, 'ast> Collector<'a, 'ast> {
    pub(crate) fn new(
        ast: &'a Ast<'ast>,
        tokens: &'a [Token],
        profile: Profile,
        map: SourceMap,
    ) -> Self {
        let mut plan = Plan::new(profile, map);
        plan.add(
            Span::new(0, ast.source().len() as u32),
            scopes!("source.json"),
        );
        Self {
            ast,
            index: TokenIndex::new(tokens),
            projection: Projection {
                ast,
                plan,
                keys: HashSet::new(),
                containers: Vec::new(),
                active: Vec::new(),
                next: 0,
            },
        }
    }

    fn container(&mut self, span: Span, array: bool) {
        let source = self.ast.source().as_bytes();
        let (left, right) = if array { (b'[', b']') } else { (b'{', b'}') };
        self.projection.plan.add(
            span,
            if array {
                scopes!("meta.structure.array.json")
            } else {
                scopes!("meta.structure.dictionary.json")
            },
        );
        if source.get(span.start as usize) == Some(&left) {
            self.projection.plan.add(
                Span::new(span.start, span.start + 1),
                if array {
                    scopes!("punctuation.definition.array.begin.json")
                } else {
                    scopes!("punctuation.definition.dictionary.begin.json")
                },
            );
        }
        if span.end > span.start && source.get(span.end as usize - 1) == Some(&right) {
            self.projection.plan.add(
                Span::new(span.end - 1, span.end),
                if array {
                    scopes!("punctuation.definition.array.end.json")
                } else {
                    scopes!("punctuation.definition.dictionary.end.json")
                },
            );
        }
        self.projection.containers.push(Container { span, array });
    }
}

impl<'a, 'ast> SyntaxCollector for Collector<'a, 'ast> {
    type Projection = Projection<'a, 'ast>;

    fn into_projection(self) -> Self::Projection {
        self.projection
    }
}

impl Pass for Collector<'_, '_> {
    fn enter(&mut self, node: NodeKindData) {
        match node {
            NodeKindData::ObjectExpression(node) => self.container(node.span(self.ast), false),
            NodeKindData::ArrayExpression(node) => self.container(node.span(self.ast), true),
            NodeKindData::ObjectProperty(node) => {
                let key = node.key(self.ast).span(self.ast);
                self.projection.keys.insert(key);
                if let Some(colon) = self
                    .index
                    .after(key.end)
                    .filter(|t| t.tag() == TokenTag::Colon)
                {
                    let end = self.index.after(node.span(self.ast).end).map_or(
                        node.span(self.ast).end,
                        |token| {
                            if token.tag() == TokenTag::Comma {
                                token.span().end
                            } else {
                                token.span().start
                            }
                        },
                    );
                    self.projection.plan.add(
                        Span::new(colon.span().start, end),
                        scopes!("meta.structure.dictionary.value.json"),
                    );
                    self.projection.plan.add(
                        colon.span(),
                        scopes!("punctuation.separator.dictionary.key-value.json"),
                    );
                }
            }
            _ => {}
        }
    }
}

impl TokenProjection for Projection<'_, '_> {
    type Output = Result<VscodeSyntax, InvalidOutput>;

    fn begin_tokens(&mut self) {
        for comment in self.ast.comments() {
            let span = comment.span;
            let text = &self.ast.source()[span.start as usize..span.end as usize];
            let block = text.starts_with("/*");
            let doc = text.starts_with("/**") && !text.starts_with("/**/");
            self.plan.add(
                span,
                if doc {
                    scopes!("comment.block.documentation.json")
                } else if block {
                    scopes!("comment.block.json")
                } else {
                    scopes!("comment.line.double-slash.js")
                },
            );
            self.plan.add(
                Span::new(
                    span.start,
                    (span.start + if doc { 3 } else { 2 }).min(span.end),
                ),
                scopes!("punctuation.definition.comment.json"),
            );
            if block && text.ends_with("*/") {
                self.plan.add(
                    Span::new(span.end - 2, span.end),
                    scopes!("punctuation.definition.comment.json"),
                );
            }
        }
    }

    fn token(&mut self, token: Token, _: bool) {
        let span = token.span();
        while self
            .active
            .last()
            .is_some_and(|&i| self.containers[i].span.end <= span.start)
        {
            self.active.pop();
        }
        while self
            .containers
            .get(self.next)
            .is_some_and(|c| c.span.start <= span.start)
        {
            let i = self.next;
            self.next += 1;
            if self.containers[i].span.end > span.start {
                self.active.push(i);
            }
        }
        match token.tag() {
            TokenTag::StringLiteral => self.string(span),
            TokenTag::True | TokenTag::False | TokenTag::NullLiteral => {
                self.plan.add(span, scopes!("constant.language.json"))
            }
            TokenTag::Minus => self.plan.add(span, scopes!("constant.numeric.json")),
            TokenTag::Comma => self.plan.add(
                span,
                if self
                    .active
                    .last()
                    .is_some_and(|&i| self.containers[i].array)
                {
                    scopes!("punctuation.separator.array.json")
                } else {
                    scopes!("punctuation.separator.dictionary.pair.json")
                },
            ),
            tag if tag.is_numeric_literal() => {
                self.plan.add(span, scopes!("constant.numeric.json"))
            }
            _ => {}
        }
    }

    fn finish(self) -> Self::Output {
        let Self {
            plan,
            ast,
            keys,
            containers,
            active,
            ..
        } = self;
        drop((keys, containers, active));
        plan.finish(ast.source())
    }
}

impl Projection<'_, '_> {
    fn string(&mut self, span: Span) {
        let key = self.keys.contains(&span);
        let text = &self.ast.source()[span.start as usize..span.end as usize];
        self.plan.add(
            span,
            if key {
                scopes!("string.json", "support.type.property-name.json")
            } else {
                scopes!("string.quoted.double.json")
            },
        );
        self.plan.add(
            Span::new(span.start, span.start + 1),
            if key {
                scopes!("punctuation.support.type.property-name.begin.json")
            } else {
                scopes!("punctuation.definition.string.begin.json")
            },
        );
        if text.len() > 1 && text.ends_with('"') {
            self.plan.add(
                Span::new(span.end - 1, span.end),
                if key {
                    scopes!("punctuation.support.type.property-name.end.json")
                } else {
                    scopes!("punctuation.definition.string.end.json")
                },
            );
        }
        let mut consumed = 0;
        for (offset, _) in text.match_indices('\\') {
            if offset < consumed {
                continue;
            }
            let suffix = &text[offset + 1..];
            let Some(next) = suffix.chars().next() else {
                continue;
            };
            let length = if next == 'u'
                && suffix.len() >= 5
                && suffix.as_bytes()[1..5].iter().all(u8::is_ascii_hexdigit)
            {
                5
            } else {
                next.len_utf8()
            };
            let valid = (next == 'u' && length == 5)
                || matches!(next, '"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't');
            consumed = offset + 1 + length;
            self.plan.add(
                Span::new(span.start + offset as u32, span.start + consumed as u32),
                if valid {
                    scopes!("constant.character.escape.json")
                } else {
                    scopes!("invalid.illegal.unrecognized-string-escape.json")
                },
            );
        }
    }
}
