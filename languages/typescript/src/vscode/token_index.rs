//! Find neighbors at exact AST boundaries without copying the parser's tokens.

use std::collections::HashMap;

use swc_next_ecma_parser::Token;

pub(super) enum TokenIndex<'a> {
    Ordered(&'a [Token]),
    Recovery {
        before: HashMap<u32, Token>,
        after: HashMap<u32, Token>,
    },
}

impl<'a> TokenIndex<'a> {
    pub(super) fn new(tokens: &'a [Token]) -> Self {
        if tokens
            .is_sorted_by(|a, b| a.span().start <= b.span().start && a.span().end <= b.span().end)
        {
            return Self::Ordered(tokens);
        }

        // Preserve parser order if recovery produces non-monotonic spans.
        let mut before = HashMap::new();
        let mut after = HashMap::new();
        for pair in tokens.windows(2) {
            before.insert(pair[1].span().start, pair[0]);
            after.insert(pair[0].span().end, pair[1]);
        }
        Self::Recovery { before, after }
    }

    pub(super) fn before(&self, start: u32) -> Option<Token> {
        match self {
            Self::Ordered(tokens) => {
                let i = last_at(tokens, start, |token| token.span().start)?;
                Some(tokens[i.checked_sub(1)?])
            }
            Self::Recovery { before, .. } => before.get(&start).copied(),
        }
    }

    pub(super) fn after(&self, end: u32) -> Option<Token> {
        match self {
            Self::Ordered(tokens) => {
                // Exclude the final token: it has no successor and can share
                // an end offset with the preceding token.
                let (_, with_successor) = tokens.split_last()?;
                let i = last_at(with_successor, end, |token| token.span().end)?;
                Some(tokens[i + 1])
            }
            Self::Recovery { after, .. } => after.get(&end).copied(),
        }
    }
}

// For repeated boundaries the last adjacent pair wins, as in the maps.
fn last_at(tokens: &[Token], offset: u32, boundary: impl Fn(Token) -> u32) -> Option<usize> {
    let end = tokens.partition_point(|&token| boundary(token) <= offset);
    let i = end.checked_sub(1)?;
    (boundary(tokens[i]) == offset).then_some(i)
}

#[cfg(test)]
mod tests {
    use swc_next_ecma_parser::TokenTag;

    use super::*;

    #[test]
    fn neighbors_match_the_last_adjacent_pair_at_each_boundary() {
        let a = Token::new(0, 1, TokenTag::LeftParen, 0);
        let b = Token::new(3, 5, TokenTag::Comma, 0);
        let c = Token::new(5, 5, TokenTag::RightParen, 0);
        let d = Token::new(5, 6, TokenTag::Semicolon, 0);
        let nested = Token::new(1, 6, TokenTag::LeftBrace, 0);
        for tokens in [
            &[][..],
            &[a],
            &[a, b, c],
            &[a, b, c, d],
            &[a, nested, b, c, d],
            &[a, c, b, d],
        ] {
            let index = TokenIndex::new(tokens);
            for offset in 0..=7 {
                let before = tokens.windows(2).rfind(|p| p[1].span().start == offset);
                let after = tokens.windows(2).rfind(|p| p[0].span().end == offset);
                assert_eq!(index.before(offset), before.map(|p| p[0]));
                assert_eq!(index.after(offset), after.map(|p| p[1]));
            }
        }
    }
}
