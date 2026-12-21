//! Resolve semantic overrides while scanning the syntax runs in source order.
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
};

use super::Palette;
use crate::{PreparedTheme, SemanticToken, StylePatch, TokenTypeId};

// Most files have a small set of semantic styles. Cache the result of
// applying each patch to a syntax style. A collision only evicts an entry.
type SemanticKey = (TokenTypeId, u32, usize);
const CACHE_SIZE: usize = 64;
pub(super) struct SemanticStyles {
    slots: [Option<(SemanticKey, usize)>; CACHE_SIZE],
    patches: HashMap<(TokenTypeId, u32), StylePatch>,
}

impl Default for SemanticStyles {
    fn default() -> Self {
        Self {
            slots: [None; CACHE_SIZE],
            patches: HashMap::new(),
        }
    }
}

impl SemanticStyles {
    pub(super) fn lookup(
        &mut self,
        palette: &mut Palette,
        theme: &PreparedTheme<'_>,
        syntax: usize,
        token: &SemanticToken,
    ) -> usize {
        let key = (token.kind, token.modifiers, syntax);
        let index = (token.kind.0 as usize
            ^ syntax.rotate_left(3)
            ^ (token.modifiers as usize).wrapping_mul(17))
            % self.slots.len();
        let slot = &mut self.slots[index];
        if let Some((cached, id)) = *slot
            && cached == key
        {
            return id;
        }
        let patch = self
            .patches
            .entry((token.kind, token.modifiers))
            .or_insert_with(|| theme.semantic_style(token));
        let id = palette.intern(patch.apply(palette.styles[syntax], palette.styles[0]));
        *slot = Some((key, id));
        id
    }
}

/// A cursor over ordered semantic tokens. Nonoverlapping tokens need only a
/// forward scan. Overlaps use later starts, shorter ranges then later emission.
pub(super) struct Overlay<'a> {
    tokens: &'a [SemanticToken],
    cursor: usize,
    active: BinaryHeap<(u32, Reverse<usize>, usize)>,
}

impl<'a> Overlay<'a> {
    pub(super) fn new(tokens: &'a [SemanticToken]) -> Self {
        Self {
            tokens,
            cursor: 0,
            active: BinaryHeap::new(),
        }
    }

    #[inline]
    pub(super) fn next(
        &mut self,
        start: usize,
        limit: usize,
    ) -> (usize, Option<&'a SemanticToken>) {
        if self.active.is_empty() {
            let Some(token) = self.tokens.get(self.cursor) else {
                return (limit, None);
            };
            let at = token.range.start as usize;
            if start < at {
                return (limit.min(at), None);
            }
            if self
                .tokens
                .get(self.cursor + 1)
                .is_none_or(|next| next.range.start >= token.range.end)
            {
                let end = token.range.end as usize;
                self.cursor += usize::from(end <= limit);
                return (end.min(limit), Some(token));
            }
        }
        self.overlap(start, limit)
    }

    fn overlap(&mut self, start: usize, mut end: usize) -> (usize, Option<&'a SemanticToken>) {
        while let Some(token) = self.tokens.get(self.cursor) {
            if token.range.start as usize > start {
                end = end.min(token.range.start as usize);
                break;
            }
            self.active.push((
                token.range.start,
                Reverse(token.range.end as usize),
                self.cursor,
            ));
            self.cursor += 1;
        }
        while let Some(&(.., Reverse(limit), i)) = self.active.peek() {
            if limit > start {
                return (end.min(limit), Some(&self.tokens[i]));
            }
            self.active.pop();
        }
        (end, None)
    }
}
