use std::{collections::HashMap, ops::Range};

mod semantic;
use semantic::{Overlay, SemanticStyles};

use crate::{
    ByteRange, Capture, MetadataMismatch, PreparedTheme, Style, StylePatch, Theme,
    TokenizedDocument,
};

/// A half-open byte range in the original source and its resolved style.
#[derive(Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct StyledSpan {
    pub range: Range<usize>,
    pub style: Style,
}

/// Apply a theme to the document. If the document includes syntax, its
/// vocabulary must match the theme. For repeated use with one language,
/// bind the theme once with [`Theme::prepare`].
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
    // Cap the reservation because overlapping tokens and equal styles
    // can collapse many tokens into a single span.
    let capacity = span_count_hint(document).min((1 << 20) / size_of::<StyledSpan>());
    let mut spans = Vec::with_capacity(capacity);
    visit_styles(document, theme, base_style, |range, style| {
        spans.push(StyledSpan { range, style });
    });
    spans
}

/// Renderers can consume spans as they become available.
pub(crate) fn visit_styles(
    document: &TokenizedDocument<'_>,
    theme: &PreparedTheme<'_>,
    base: Style,
    mut emit: impl FnMut(Range<usize>, Style),
) {
    let captures = &theme.captures;
    // The common syntax-only path needs no per-document palette.
    if base == theme.base_style
        && document.vscode_syntax().is_none()
        && document.semantic_tokens().is_empty()
    {
        return visit_syntax(document, &captures.ids, |range, id| {
            emit(range, captures.palette.styles[id])
        });
    }
    let mut palette = if base == theme.base_style {
        captures.palette.clone()
    } else {
        Palette::new(base)
    };
    palette.visit(document, theme, |range, id, colors| emit(range, colors[id]));
}

pub(crate) fn span_count_hint(document: &TokenizedDocument<'_>) -> usize {
    let count = match document.vscode_syntax() {
        Some(syntax) => syntax.indexed_runs().len(),
        None => document.captures().map_or(0, <[Capture]>::len),
    };
    count
        .max(document.semantic_tokens().len())
        .min(document.source().len())
}

/// Keep the original patches so overlays can distinguish an inherited
/// background from an explicit color equal to the document background.
pub(crate) struct CaptureStyles {
    pub(crate) palette: Palette,
    ids: Vec<Option<usize>>,
    rules: Vec<Option<StylePatch>>,
}

impl CaptureStyles {
    pub(crate) fn new(base: Style, rules: Vec<Option<StylePatch>>) -> Self {
        let mut palette = Palette::new(base);
        let ids = palette.bind(&rules);
        Self {
            palette,
            ids,
            rules,
        }
    }
}

pub(crate) const COMMON_STYLES: usize = 16;

/// Use the same IDs for equal styles even when their syntax and semantic
/// origins differ. Index zero is the default style, including unstyled gaps.
#[derive(Clone)]
pub(crate) struct Palette {
    pub(crate) styles: Vec<Style>,
    extra: HashMap<Style, usize>,
}

impl Palette {
    fn new(base: Style) -> Self {
        Self {
            styles: vec![base],
            extra: HashMap::new(),
        }
    }

    fn bind(&mut self, rules: &[Option<StylePatch>]) -> Vec<Option<usize>> {
        let base = self.styles[0];
        rules
            .iter()
            .map(|rule| Some(self.intern(rule.as_ref()?.apply(base, base))))
            .collect()
    }

    fn intern(&mut self, style: Style) -> usize {
        if let Some(id) = self
            .styles
            .iter()
            .take(COMMON_STYLES)
            .position(|s| *s == style)
        {
            return id;
        }
        let id = self.styles.len();
        if id < COMMON_STYLES {
            self.styles.push(style);
            return id;
        }
        *self.extra.entry(style).or_insert_with(|| {
            self.styles.push(style);
            id
        })
    }

    pub(crate) fn visit(
        &mut self,
        document: &TokenizedDocument<'_>,
        theme: &PreparedTheme<'_>,
        mut emit: impl FnMut(Range<usize>, usize, &[Style]),
    ) {
        let local;
        let ids = if let Some(syntax) = document.vscode_syntax() {
            // Prefix IDs are local to the document.
            local = self.bind(&syntax.styles(theme));
            &local
        } else if self.styles[0] != theme.base_style {
            local = self.bind(&theme.captures.rules);
            &local
        } else {
            &theme.captures.ids
        };
        let tokens = document.semantic_tokens();
        if tokens.is_empty() {
            return visit_syntax(document, ids, |range, id| emit(range, id, &self.styles));
        }
        let mut semantic = Overlay::new(tokens);
        let mut output = Spans::default();
        let mut cache = SemanticStyles::default();
        visit_syntax(document, ids, |range, syntax| {
            let mut start = range.start;
            while start < range.end {
                let (end, token) = semantic.next(start, range.end);
                let id = match token {
                    Some(token) => cache.lookup(self, theme, syntax, token),
                    None => syntax,
                };
                output.change(start, id, &mut |range, id| emit(range, id, &self.styles));
                start = end;
            }
        });
        output.finish(document.source().len(), &mut |range, id| {
            emit(range, id, &self.styles)
        });
    }
}

/// Starting offset and palette index of the unfinished span.
#[derive(Default)]
struct Spans {
    start: usize,
    style: usize,
}

impl Spans {
    #[inline(always)]
    fn change(&mut self, at: usize, next: usize, emit: &mut impl FnMut(Range<usize>, usize)) {
        if self.style != next {
            self.finish(at, emit);
            self.start = at;
            self.style = next;
        }
    }

    #[inline(always)]
    fn finish(&self, end: usize, emit: &mut impl FnMut(Range<usize>, usize)) {
        if self.start < end {
            emit(self.start..end, self.style);
        }
    }
}

/// An unmatched rule lets an enclosing capture show through. An explicit
/// reset to the base style still participates in precedence.
fn visit_syntax(
    document: &TokenizedDocument<'_>,
    ids: &[Option<usize>],
    mut emit: impl FnMut(Range<usize>, usize),
) {
    let mut spans = Spans::default();
    let mut end = 0;
    let mut push = |range: ByteRange, id| {
        let start = range.start as usize;
        debug_assert!(start >= end);
        if end < start {
            spans.change(end, 0, &mut emit);
        }
        spans.change(start, id, &mut emit);
        end = range.end as usize;
    };
    if let Some(syntax) = document.vscode_syntax() {
        for &(range, id) in syntax.indexed_runs() {
            if let Some(style) = ids[id] {
                push(range, style);
            }
        }
    } else if let Some(captures) = document.captures() {
        visit_captures(captures, ids, push);
    }
    let len = document.source().len();
    if end < len {
        spans.change(end, 0, &mut emit);
    }
    spans.finish(len, &mut emit);
}

fn visit_captures(
    captures: &[Capture],
    ids: &[Option<usize>],
    mut push: impl FnMut(ByteRange, usize),
) {
    // A disjoint capture needs no stack. Save only an enclosing style
    // that can become visible again after a shorter capture ends.
    let mut outer = Vec::new();
    let mut current = None;
    let mut cursor = 0;
    for capture in captures {
        let Some(style) = ids[capture.kind.0 as usize] else {
            continue;
        };
        let start = capture.range.start;
        let end = capture.range.end;
        while let Some((limit, previous)) = current {
            if cursor < start {
                let to = start.min(limit);
                push((cursor..to).into(), previous);
                cursor = to;
            }
            if limit > end {
                outer.push((limit, previous));
                break;
            }
            current = outer.pop();
        }
        current = Some((end, style));
        cursor = start;
    }
    while let Some((end, style)) = current {
        push((cursor..end).into(), style);
        cursor = end;
        current = outer.pop();
    }
}
