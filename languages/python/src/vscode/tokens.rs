//! Token positions and paired delimiters shared by AST projections.

use ruff_python_ast::token::{Token, TokenKind};
use ruff_text_size::{Ranged, TextRange, TextSize};
use std::collections::HashMap;

pub(super) struct TokenIndex<'a> {
    pub(super) tokens: &'a [Token],
    pairs: HashMap<usize, usize>,
    significant: Vec<usize>,
}

impl<'a> TokenIndex<'a> {
    pub(super) fn new(tokens: &'a [Token]) -> Self {
        let mut pairs = HashMap::new();
        let mut stack = Vec::new();
        for (index, token) in tokens.iter().enumerate() {
            match token.kind() {
                TokenKind::Lpar | TokenKind::Lsqb | TokenKind::Lbrace => stack.push(index),
                TokenKind::Rpar | TokenKind::Rsqb | TokenKind::Rbrace => {
                    if let Some(open) = stack.pop() {
                        pairs.insert(open, index);
                    }
                }
                _ => {}
            }
        }
        let significant = tokens
            .iter()
            .enumerate()
            .filter_map(|(index, token)| {
                (!token.range().is_empty() && !trivia(token.kind())).then_some(index)
            })
            .collect();
        Self {
            tokens,
            pairs,
            significant,
        }
    }

    pub(super) fn at(&self, start: TextSize) -> usize {
        self.tokens.partition_point(|token| token.start() < start)
    }

    pub(super) fn after(&self, end: TextSize) -> Option<Token> {
        let index = self
            .significant
            .partition_point(|&index| self.tokens[index].start() < end);
        self.significant.get(index).map(|&index| self.tokens[index])
    }

    pub(super) fn before(&self, start: TextSize) -> Option<Token> {
        let index = self
            .significant
            .partition_point(|&index| self.tokens[index].start() < start);
        index
            .checked_sub(1)
            .map(|index| self.tokens[self.significant[index]])
    }

    // In a truncated expression the last closing delimiter may belong to a
    // child. Only the opener paired with that token can end its scope here.
    pub(super) fn closing(&self, span: TextRange, kind: TokenKind) -> Option<Token> {
        let open = self.at(span.start());
        let close = self.tokens[*self.pairs.get(&open)?];
        (close.kind() == kind && close.end() == span.end()).then_some(close)
    }

    pub(super) fn top_level(&self, within: TextRange) -> impl Iterator<Item = Token> + '_ {
        let mut index = self.at(within.start());
        std::iter::from_fn(move || {
            while let Some(&token) = self.tokens.get(index) {
                if token.start() >= within.end() {
                    return None;
                }
                index = self.pairs.get(&index).map_or(index + 1, |close| close + 1);
                if !token.range().is_empty() && !trivia(token.kind()) {
                    return Some(token);
                }
            }
            None
        })
    }

    pub(super) fn within(&self, within: TextRange) -> &[Token] {
        &self.tokens[self.at(within.start())..self.at(within.end())]
    }
}

fn trivia(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Comment
            | TokenKind::Indent
            | TokenKind::Dedent
            | TokenKind::Newline
            | TokenKind::NonLogicalNewline
    )
}
