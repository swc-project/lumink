//! Resolve AST spans to parser tokens during collection, then read facts by token ordinal.

use std::collections::HashMap;

use swc_next_ecma_ast::Span;
use swc_next_ecma_parser::{Token, TokenTag};

// SWC packs flags above the tag byte. Check both uniqueness and exhaustiveness
// at compile time so lexer changes cannot silently alias two projections.
macro_rules! lexical_roles {
    ($token:ident, default: $ty:ty = $default:expr, $($role:expr => [$($tag:ident),+ $(,)?]),+ $(,)?) => {{
        const _: fn(swc_next_ecma_parser::TokenTag) = |tag| match tag {
            $($(swc_next_ecma_parser::TokenTag::$tag)|+)|+ => (),
        };
        static ROLES: [$ty; 256] = {
            let mut seen = [false; 256];
            let mut roles = [$default; 256];
            $($(
                let index = swc_next_ecma_parser::TokenTag::$tag as usize & 0xff;
                assert!(!std::mem::replace(&mut seen[index], true));
                roles[index] = $role;
            )+)+
            roles
        };
        ROLES[$token as usize & 0xff]
    }};
}

pub(super) use lexical_roles;

pub(super) enum TokenIndex<'a> {
    Ordered(&'a [Token]),
    Recovery {
        tokens: &'a [Token],
        before: HashMap<u32, Token>,
        after: HashMap<u32, Token>,
    },
}

impl<'a> TokenIndex<'a> {
    pub(super) fn new(tokens: &'a [Token]) -> Self {
        Self::with_recovery_filter(tokens, |_| true, |_| true)
    }

    /// Callers always check the neighbor's tag. When recovery produces
    /// repeated boundaries, only matching tags may replace a prior candidate.
    pub(super) fn with_recovery_filter(
        tokens: &'a [Token],
        before_tag: impl Fn(TokenTag) -> bool,
        after_tag: impl Fn(TokenTag) -> bool,
    ) -> Self {
        // The final token can share an end with its predecessor. Its end
        // is never searched: there is no successor.
        if tokens.split_last().is_none_or(|(last, head)| {
            head.is_sorted_by(|a, b| a.start() < b.start() && a.end() < b.end())
                && head.last().is_none_or(|t| t.start() < last.start())
        }) {
            return Self::Ordered(tokens);
        }

        // A repeated boundary needs the last eligible pair in parser order.
        let mut before = HashMap::new();
        let mut after = HashMap::new();
        for &[left, right] in tokens.array_windows() {
            if before_tag(left.tag()) {
                before.insert(right.start(), left);
            }
            if after_tag(right.tag()) {
                after.insert(left.end(), right);
            }
        }
        Self::Recovery {
            tokens,
            before,
            after,
        }
    }

    pub(super) fn before(&self, start: u32) -> Option<Token> {
        match self {
            Self::Ordered(tokens) => {
                let i = tokens.binary_search_by_key(&start, |t| t.start()).ok()?;
                Some(tokens[i.checked_sub(1)?])
            }
            Self::Recovery { before, .. } => before.get(&start).copied(),
        }
    }

    pub(super) fn after(&self, end: u32) -> Option<Token> {
        match self {
            Self::Ordered(tokens) => {
                let (_, head) = tokens.split_last()?;
                let i = head.binary_search_by_key(&end, |t| t.end()).ok()?;
                Some(tokens[i + 1])
            }
            Self::Recovery { after, .. } => after.get(&end).copied(),
        }
    }

    pub(super) fn facts<T: Copy>(&self) -> TokenFacts<'a, T> {
        match *self {
            Self::Ordered(tokens) => TokenFacts::Ordered {
                tokens,
                cursor: 0,
                slots: vec![None; tokens.len()],
            },
            Self::Recovery { tokens, .. } => TokenFacts::Recovery {
                tokens,
                by_span: HashMap::new(),
            },
        }
    }
}

/// One slot per token in parser order. On recovery, equal spans must share
/// the same fact even when their tokens are not adjacent.
pub(super) enum TokenFacts<'a, T> {
    Ordered {
        tokens: &'a [Token],
        cursor: usize,
        slots: Vec<Option<T>>,
    },
    Recovery {
        tokens: &'a [Token],
        by_span: HashMap<Span, T>,
    },
}

impl<T: Copy> TokenFacts<'_, T> {
    pub(super) fn insert(&mut self, span: Span, value: T) {
        self.record(span, value, true);
    }

    pub(super) fn or_insert(&mut self, span: Span, value: T) {
        self.record(span, value, false);
    }

    #[inline]
    fn record(&mut self, span: Span, value: T, replace: bool) {
        match self {
            Self::Ordered {
                tokens,
                cursor,
                slots,
            } => {
                let Some(i) = locate(tokens, *cursor, span) else {
                    return;
                };
                *cursor = i;
                let slot = &mut slots[i];
                if replace || slot.is_none() {
                    *slot = Some(value);
                }
            }
            Self::Recovery { by_span, .. } => record_recovery(by_span, span, value, replace),
        }
    }

    pub(super) fn finish(self) -> Vec<Option<T>> {
        match self {
            Self::Ordered { slots, .. } => slots,
            Self::Recovery { tokens, by_span } => tokens
                .iter()
                .map(|t| by_span.get(&t.span()).copied())
                .collect(),
        }
    }
}

#[cold]
fn record_recovery<T>(by_span: &mut HashMap<Span, T>, span: Span, value: T, replace: bool) {
    if replace {
        by_span.insert(span, value);
    } else {
        by_span.entry(span).or_insert(value);
    }
}

const LOCAL_WINDOW: usize = 12;

// A parent often specializes a name just before its leaf. For a member
// call, traversal goes back to the receiver before revisiting the name.
#[inline]
fn locate(tokens: &[Token], mut cursor: usize, span: Span) -> Option<usize> {
    let first = tokens.get(cursor)?;
    if first.start() > span.start {
        return locate_before(&tokens[..cursor], span);
    }
    let limit = (cursor + LOCAL_WINDOW).min(tokens.len());
    while cursor < limit {
        let token = tokens[cursor];
        if token.start() >= span.start {
            return (token.span() == span).then_some(cursor);
        }
        cursor += 1;
    }
    let i = locate_distant(&tokens[cursor..], span)?;
    Some(cursor + i)
}

#[inline(never)]
fn locate_before(tokens: &[Token], span: Span) -> Option<usize> {
    for (i, token) in tokens.iter().enumerate().rev().take(LOCAL_WINDOW) {
        if token.start() <= span.start {
            return (token.span() == span).then_some(i);
        }
    }
    locate_distant(tokens, span)
}

#[inline(never)]
fn locate_distant(tokens: &[Token], span: Span) -> Option<usize> {
    let i = tokens
        .binary_search_by_key(&span.start, |t| t.start())
        .ok()?;
    (tokens[i].end() == span.end).then_some(i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facts_match_exact_spans_across_forward_and_backward_jumps() {
        let tokens: Vec<_> = (0..48)
            .map(|i| Token::new(i * 2, i * 2 + 1, TokenTag::Comma, 0))
            .collect();
        let mut facts = TokenIndex::new(&tokens).facts();
        let mut expected = vec![None; tokens.len()];
        for i in [0, 1, 3, 17, 40, 16, 2, 47, 46] {
            facts.insert(tokens[i].span(), i);
            expected[i] = Some(i);
        }
        // AST spans can include trivia or cover several tokens.
        for span in [Span::new(3, 4), Span::new(4, 7), Span::new(99, 100)] {
            facts.insert(span, 99);
        }
        facts.insert(tokens[0].span(), 48);
        expected[0] = Some(48);
        assert_eq!(facts.finish(), expected);
    }

    #[test]
    fn parent_roles_and_explicit_suppression_survive_leaf_defaults() {
        let a = Token::new(0, 1, TokenTag::Class, 0);
        let b = Token::new(3, 5, TokenTag::Type, 0);
        for tokens in [&[a, b][..], &[b, a, b], &[a, a, b]] {
            let mut facts = TokenIndex::new(tokens).facts();
            facts.or_insert(a.span(), None);
            facts.or_insert(b.span(), Some(1));
            facts.insert(b.span(), Some(2));
            for token in tokens {
                facts.or_insert(token.span(), Some(3));
            }
            let slots = facts.finish();
            for (i, &token) in tokens.iter().enumerate() {
                assert_eq!(slots[i], Some((token == b).then_some(2)));
            }
        }
    }

    #[test]
    fn recovery_keeps_the_last_eligible_punctuation() {
        let colon = Token::new(0, 1, TokenTag::Colon, 0);
        let question = Token::new(1, 1, TokenTag::Question, 0);
        let comma = Token::new(1, 2, TokenTag::Comma, 0);
        let tokens = [colon, question, comma];
        let index = TokenIndex::with_recovery_filter(
            &tokens,
            |tag| tag == TokenTag::Colon,
            |tag| tag == TokenTag::Question,
        );
        assert_eq!(index.before(1), Some(colon));
        assert_eq!(index.after(1), Some(question));
    }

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
