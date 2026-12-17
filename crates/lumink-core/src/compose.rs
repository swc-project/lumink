//! Overlay base, capture, and semantic styles into source-ordered spans.

use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
    ops::Range,
};

use crate::{Capture, MetadataMismatch, PreparedTheme, Style, Theme, TokenizedDocument};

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
    let mut spans = Vec::new();
    visit_styles(document, theme, base_style, |range, style| {
        spans.push(StyledSpan { range, style });
    });
    spans
}

/// Compose into the requested output. Only a document needs to keep the spans.
pub(crate) fn visit_styles(
    document: &TokenizedDocument<'_>,
    theme: &PreparedTheme<'_>,
    base: Style,
    emit: impl FnMut(Range<usize>, Style),
) {
    let scopes;
    let rules = if let Some(syntax) = document.vscode_syntax() {
        scopes = syntax.styles(theme);
        &scopes
    } else {
        &theme.captures
    };
    let resolve = |id: usize| rules[id].map(|patch| patch.apply(base, base));
    let tokens = document.semantic_tokens();
    if tokens.is_empty() {
        return visit_syntax(document, base, resolve, emit);
    }

    // Semantic tokens retain LSP emission order at equal starts. The heap
    // breaks ties by shorter range and then later emission.
    let mut pending = tokens.iter().enumerate().peekable();
    let mut active = BinaryHeap::new();
    let mut cache = HashMap::new();
    let mut spans = Spans::new(base, emit);
    visit_syntax(document, base, resolve, |range, syntax| {
        let mut start = range.start;
        while start < range.end {
            while let Some((id, token)) = pending.next_if(|(_, t)| t.range.start as usize <= start)
            {
                active.push((token.range.start, Reverse(token.range.end as usize), id));
            }
            while active.peek().is_some_and(|(_, end, _)| end.0 <= start) {
                active.pop();
            }
            let mut end = range.end;
            if let Some((_, next)) = pending.peek() {
                end = end.min(next.range.start as usize);
            }
            let style = if let Some(&(_, Reverse(limit), id)) = active.peek() {
                end = end.min(limit);
                let token = &tokens[id];
                let patch = cache
                    .entry((token.kind, token.modifiers))
                    .or_insert_with(|| theme.semantic_style(token));
                patch.apply(syntax, base)
            } else {
                syntax
            };
            spans.change(start, style);
            start = end;
        }
    });
    spans.finish(document.source().len());
}

/// Hold just the start and style of the unfinished span. This works for
/// both full styles and tag IDs and merges across overlay boundaries.
struct Spans<T, F> {
    start: usize,
    style: T,
    emit: F,
}

impl<T: Copy + Eq, F: FnMut(Range<usize>, T)> Spans<T, F> {
    fn new(style: T, emit: F) -> Self {
        Self {
            start: 0,
            style,
            emit,
        }
    }

    #[inline]
    fn change(&mut self, at: usize, next: T) {
        if self.style != next {
            self.finish(at);
            self.start = at;
            self.style = next;
        }
    }

    #[inline]
    fn finish(&mut self, end: usize) {
        if self.start < end {
            (self.emit)(self.start..end, self.style);
        }
    }
}

/// Visit maximal equal-style spans for one syntax stream.
/// Resolve each capture kind or scope prefix to a style or its HTML tag ID.
/// An absent rule lets an enclosing capture show through. An explicit reset
/// to the base style still participates in precedence.
pub(crate) fn visit_syntax<T: Copy + Eq>(
    document: &TokenizedDocument<'_>,
    base: T,
    resolve: impl Fn(usize) -> Option<T>,
    emit: impl FnMut(Range<usize>, T),
) {
    let mut spans = Spans::new(base, emit);
    let mut end = 0;
    let mut push = |range: Range<usize>, style| {
        if end < range.start {
            spans.change(end, base);
        }
        spans.change(range.start, style);
        end = range.end;
    };
    if let Some(syntax) = document.vscode_syntax() {
        // Runs are disjoint. Line endings and unstyled runs leave gaps.
        for &(range, id) in syntax.indexed_runs() {
            if let Some(style) = resolve(id) {
                push(range.start as usize..range.end as usize, style);
            }
        }
    } else if let Some(captures) = document.captures() {
        visit_captures(captures, resolve, push);
    }
    let len = document.source().len();
    if end < len {
        spans.change(end, base);
    }
    spans.finish(len);
}

fn visit_captures<T: Copy>(
    captures: &[Capture],
    resolve: impl Fn(usize) -> Option<T>,
    mut push: impl FnMut(Range<usize>, T),
) {
    // Collection orders equal starts longest first, retaining emission order
    // for ties. Each new styled capture therefore wins at its start.
    let mut active = Vec::<(usize, T)>::new();
    let mut cursor = 0;
    for capture in captures {
        let Some(style) = resolve(capture.kind.0 as usize) else {
            continue;
        };
        let start = capture.range.start as usize;
        let end = capture.range.end as usize;
        while let Some(&(limit, outer)) = active.last() {
            if cursor < start {
                let to = limit.min(start);
                push(cursor..to, outer);
                cursor = to;
            }
            // Only a capture extending beyond the new winner can resume.
            if limit > end {
                break;
            }
            active.pop();
        }
        active.push((end, style));
        cursor = start;
    }
    for (end, style) in active.into_iter().rev() {
        push(cursor..end, style);
        cursor = end;
    }
}
