//! Overlay base, capture, and semantic styles into source-ordered spans.

use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
    iter::Peekable,
    ops::Range,
};

use crate::{ByteRange, MetadataMismatch, PreparedTheme, Style, Theme, TokenizedDocument};

#[derive(Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct StyledSpan {
    pub range: Range<usize>,
    pub style: Style,
}

/// Apply a theme to a tokenized document.
/// The theme and document must use the same syntax mode.
pub fn compose(
    document: &TokenizedDocument<'_>,
    theme: &Theme<'_>,
) -> Result<Vec<StyledSpan>, MetadataMismatch> {
    theme.prepare(document.metadata()).compose(document)
}

pub(crate) fn compose_prepared(
    document: &TokenizedDocument<'_>,
    theme: &PreparedTheme<'_>,
) -> Vec<StyledSpan> {
    compose_prepared_over(document, theme, theme.base_style)
}

pub(crate) fn compose_prepared_over(
    document: &TokenizedDocument<'_>,
    theme: &PreparedTheme<'_>,
    base_style: Style,
) -> Vec<StyledSpan> {
    let source = document.source();
    let vscode = document.vscode_syntax();
    // Resolve each shared prefix once, in parent-before-child order.
    let stack_styles;
    let styles = if let Some(syntax) = vscode {
        stack_styles = syntax.styles(theme);
        &stack_styles
    } else {
        &theme.captures
    };
    let zed_runs = document
        .captures()
        .unwrap_or_default()
        .iter()
        .map(|capture| (capture.range, capture.kind.0 as usize));
    let vscode_runs = vscode
        .into_iter()
        .flat_map(|syntax| syntax.indexed_runs())
        .copied();
    let semantic = document.semantic_tokens();
    let mut syntax_runs =
        ActiveRuns::new(zed_runs.chain(vscode_runs).enumerate().filter_map(
            |(index, (range, id))| styles[id].map(|_| Interval::new(range, index, id)),
        ));
    let mut semantic_runs = ActiveRuns::new(
        semantic
            .iter()
            .enumerate()
            .map(|(index, token)| Interval::new(token.range, index, index)),
    );
    let mut semantic_styles = HashMap::new();
    let mut result: Vec<StyledSpan> = Vec::new();
    let mut start = 0;
    while start < source.len() {
        let mut style = base_style;
        let mut end = source.len();
        if let Some(overlay) = syntax_runs
            .winner(start, &mut end)
            .and_then(|id| styles[id])
        {
            style = overlay.apply(style, base_style);
        }
        if let Some(index) = semantic_runs.winner(start, &mut end) {
            let token = &semantic[index];
            let overlay = *semantic_styles
                .entry((token.kind, token.modifiers))
                .or_insert_with(|| theme.semantic_style(token));
            style = overlay.apply(style, base_style);
        }
        if let Some(previous) = result.last_mut().filter(|previous| previous.style == style) {
            previous.range.end = end;
        } else {
            result.push(StyledSpan {
                range: start..end,
                style,
            });
        }
        start = end;
    }
    result
}

// Heap priority for both streams: later start, shorter range, later emission.
#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
struct Interval {
    start: usize,
    end: Reverse<usize>,
    order: usize,
    id: usize,
}

impl Interval {
    fn new(range: ByteRange, order: usize, id: usize) -> Self {
        Self {
            start: range.start as usize,
            end: Reverse(range.end as usize),
            order,
            id,
        }
    }
}

struct ActiveRuns<I: Iterator<Item = Interval>> {
    pending: Peekable<I>,
    active: BinaryHeap<Interval>,
}

impl<I: Iterator<Item = Interval>> ActiveRuns<I> {
    fn new(pending: I) -> Self {
        Self {
            pending: pending.peekable(),
            active: BinaryHeap::new(),
        }
    }

    /// Select the winning interval and shorten the output run to the next
    /// boundary at which that winner can change. Hidden intervals expire lazily.
    fn winner(&mut self, start: usize, end: &mut usize) -> Option<usize> {
        while let Some(run) = self.pending.next_if(|run| run.start <= start) {
            self.active.push(run);
        }
        while self.active.peek().is_some_and(|run| run.end.0 <= start) {
            self.active.pop();
        }
        if let Some(next) = self.pending.peek() {
            *end = (*end).min(next.start);
        }
        let winner = self.active.peek()?;
        *end = (*end).min(winner.end.0);
        Some(winner.id)
    }
}
