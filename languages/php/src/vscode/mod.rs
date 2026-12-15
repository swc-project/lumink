//! Native CST contexts and lexer leaves for VS Code's PHP scope vocabulary.

use lumink_core::{ByteRange, InvalidOutput, VscodeSyntax, VscodeSyntaxBuilder};
use mago_database::file::FileId;
use mago_span::{HasSpan, Span};
use mago_syntax::{
    cst::Program,
    token::{Token, TokenKind},
    walker::Walker,
};
use std::{cmp::Reverse, collections::HashMap};

mod builtins;
mod lexical;
mod strings;
mod structure;

type Scopes = &'static [&'static str];

struct Layer {
    range: ByteRange,
    scopes: Scopes,
}

struct Collector<'source> {
    source: &'source str,
    tokens: Vec<Token<'source>>,
    layers: Vec<Layer>,
    leaves: HashMap<(u32, u32), Scopes>,
    quotes: Vec<strings::Quote>,
    exception_hint: Option<ByteRange>,
}

pub(super) fn collect<'source>(
    program: &Program<'_>,
    file: FileId,
    source: &'source str,
) -> Plan<'source> {
    let mut plan = Collector {
        source,
        tokens: crate::collect::tokens(file, source).collect(),
        layers: Vec::new(),
        leaves: HashMap::new(),
        quotes: Vec::new(),
        exception_hint: None,
    };
    plan.layer((0..source.len() as u32).into(), &["text.html.php"]);
    plan.php_regions();
    structure::Contexts.walk_program(program, &mut plan);
    plan.project_tokens();
    Plan {
        source,
        layers: plan.layers,
    }
}

impl Collector<'_> {
    fn layer(&mut self, range: ByteRange, scopes: Scopes) {
        if range.start != range.end && !scopes.is_empty() {
            self.layers.push(Layer { range, scopes });
        }
    }
    fn node(&mut self, node: &impl HasSpan, scopes: Scopes) {
        self.layer(range(node.span()), scopes);
    }
    fn name(&mut self, node: &impl HasSpan, scopes: Scopes) {
        let r = range(node.span());
        self.leaves.insert((r.start, r.end), scopes);
    }
    fn variable(&mut self, range: ByteRange, scopes: Scopes) {
        self.layer(range, scopes);
        if self.source.as_bytes().get(range.start as usize) == Some(&b'$') {
            self.layer(
                (range.start..range.start + 1).into(),
                &["punctuation.definition.variable.php"],
            );
        }
    }
    fn php_regions(&mut self) {
        let mut open = None;
        for index in 0..self.tokens.len() {
            let token = self.tokens[index];
            match token.kind {
                TokenKind::OpenTag | TokenKind::ShortOpenTag | TokenKind::EchoTag => {
                    open = Some(token)
                }
                TokenKind::CloseTag => {
                    if let Some(begin) = open.take() {
                        self.php_region(begin, Some(token));
                    }
                }
                _ => {}
            }
        }
        if let Some(begin) = open {
            self.php_region(begin, None);
        }
    }
    fn php_region(&mut self, begin: Token<'_>, end: Option<Token<'_>>) {
        let opening = token_range(begin);
        let closing = end.map(|t| token_range(t));
        let finish = closing.map_or(self.source.len() as u32, |r| r.end);
        let first_question = self.source[opening.end as usize..]
            .find('?')
            .map(|i| opening.end as usize + i);
        let line = first_question.is_some_and(|i| self.source.as_bytes().get(i + 1) == Some(&b'>'));
        self.layer(
            (opening.start..finish).into(),
            if line {
                &["meta.embedded.line.php"]
            } else {
                &["meta.embedded.block.php"]
            },
        );
        self.layer(opening, &["punctuation.section.embedded.begin.php"]);
        self.layer(
            (opening.end..closing.map_or(finish, |r| r.start)).into(),
            &["source.php"],
        );
        if let Some(closing) = closing {
            self.layer(closing, &["punctuation.section.embedded.end.php"]);
            self.layer((closing.start..closing.start + 1).into(), &["source.php"]);
        }
    }
    fn project_tokens(&mut self) {
        for index in 0..self.tokens.len() {
            let token = self.tokens[index];
            let r = token_range(token);
            if matches!(
                token.kind,
                TokenKind::OpenTag
                    | TokenKind::ShortOpenTag
                    | TokenKind::EchoTag
                    | TokenKind::CloseTag
                    | TokenKind::InlineText
            ) {
                continue;
            }
            if let Some(&scopes) = self.leaves.get(&(r.start, r.end)) {
                if matches!(
                    token.kind,
                    TokenKind::Variable | TokenKind::StringVariableName
                ) {
                    self.variable(r, scopes);
                } else {
                    self.layer(r, scopes);
                }
                continue;
            }
            lexical::token(self, token);
        }
    }
}

pub(super) struct Plan<'source> {
    source: &'source str,
    layers: Vec<Layer>,
}

impl Plan<'_> {
    pub(super) fn finish(mut self) -> Result<VscodeSyntax, InvalidOutput> {
        // Nest native PHP regions before registering them with the
        // shared assembler. Equal envelopes retain CST/lexical registration order.
        self.layers
            .sort_by_key(|layer| (layer.range.start, Reverse(layer.range.end)));
        self.layers
            .into_iter()
            .map(|layer| (layer.range, layer.scopes))
            .collect::<VscodeSyntaxBuilder>()
            .finish(self.source)
    }
}

fn range(span: Span) -> ByteRange {
    (span.start.offset..span.end.offset).into()
}

fn token_range(token: Token<'_>) -> ByteRange {
    (token.start.offset..token.start.offset + token.value.len() as u32).into()
}
