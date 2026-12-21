//! Stream runs while parser regions are open. A parent can report later
//! fields (a closing delimiter or the next quote prefix) before its children.
//! Each level walks those disjoint fields once, in the order supplied.

use super::{Event, ROOT, Scopes, Span};
use lumink_core::{InvalidOutput, VscodeSyntax, VscodeSyntaxBuilder};

#[derive(Clone, Copy)]
struct Field {
    span: Span,
    scopes: Scopes,
}

#[derive(Default)]
pub(super) struct Fields {
    items: Vec<Field>,
}

impl Fields {
    pub(super) fn push(&mut self, span: impl Into<Span>, scopes: Scopes) {
        let span = span.into();
        if span.start < span.end && !scopes.is_empty() {
            self.items.push(Field { span, scopes });
        }
    }

    // A continuation line may start with a quote or list prefix. Only
    // contiguous fragments share a scope across a physical line break.
    pub(super) fn fragments(&mut self, event: &Event<'_>, span: Span, scopes: Scopes) {
        let mut fragments = event.fragments_in(span);
        let Some(mut range) = fragments.next() else {
            return;
        };
        for fragment in fragments {
            if range.end == fragment.start {
                range.end = fragment.end;
            } else {
                self.push(range, scopes);
                range = fragment;
            }
        }
        self.push(range, scopes);
    }
}

struct Level {
    // Unconsumed fields in the shared scratch space.
    index: usize,
    end: usize,
    // Earliest change in this level or any of its ancestors.
    next: u32,
    active: bool,
}

pub(super) struct Runs<'a> {
    source: &'a str,
    builder: VscodeSyntaxBuilder,
    cursor: u32,
    levels: Vec<Level>,
    fields: Fields,
}

impl<'a> Runs<'a> {
    pub(super) fn new(source: &'a str) -> Self {
        let mut builder = VscodeSyntaxBuilder::new();
        builder.enter_scopes(ROOT);
        Self {
            source,
            builder,
            cursor: 0,
            levels: Vec::new(),
            fields: Fields::default(),
        }
    }

    pub(super) fn depth(&self) -> usize {
        self.levels.len()
    }

    fn next(&self) -> u32 {
        self.levels.last().map_or(u32::MAX, |level| level.next)
    }

    pub(super) fn enter(&mut self, span: impl Into<Span>, scopes: Scopes) {
        self.fields(|fields| fields.push(span, scopes));
    }

    pub(super) fn fields(&mut self, fill: impl FnOnce(&mut Fields)) {
        let index = self.fields.items.len();
        fill(&mut self.fields);
        let fields = &self.fields.items[index..];
        let Some(first) = fields.first() else { return };
        debug_assert!(
            fields
                .windows(2)
                .all(|pair| pair[0].span.end <= pair[1].span.start)
        );
        debug_assert!(
            self.cursor <= first.span.start,
            "{} > {:?}",
            self.cursor,
            first.span
        );
        self.levels.push(Level {
            index,
            end: self.fields.items.len(),
            next: self.next().min(first.span.start),
            active: false,
        });
    }

    // All children have been consumed. Emit any remaining fields directly
    // under their parent, without entering a scope for every delimiter.
    pub(super) fn leave(&mut self, depth: usize) {
        while self.levels.len() > depth {
            let level = self.levels.pop().unwrap();
            if level.active {
                self.builder
                    .leave_scopes(self.fields.items[level.index].scopes.len());
            }
            for index in level.index..level.end {
                let field = self.fields.items[index];
                self.advance(field.span.start, &[]);
                self.advance(field.span.end, field.scopes);
            }
            self.fields
                .items
                .truncate(self.levels.last().map_or(0, |l| l.end));
        }
    }

    // A changed prefix invalidates only the scopes above it. For example
    // a quoted multiline link pauses at '>' and resumes inside the quote.
    fn refresh(&mut self) {
        let fields = &self.fields.items;
        let mut first = self.levels.len();
        while first > 0 && self.levels[first - 1].next <= self.cursor {
            first -= 1;
            let level = &self.levels[first];
            if level.active {
                self.builder.leave_scopes(fields[level.index].scopes.len());
            }
        }
        let (parents, changed) = self.levels.split_at_mut(first);
        let mut next = parents.last().map_or(u32::MAX, |level| level.next);
        for level in changed {
            level.active = false;
            while level.index < level.end && fields[level.index].span.end <= self.cursor {
                level.index += 1;
            }
            if level.index < level.end {
                let field = &fields[level.index];
                if field.span.start <= self.cursor {
                    level.active = true;
                    self.builder.enter_scopes(field.scopes);
                    next = next.min(field.span.end);
                } else {
                    next = next.min(field.span.start);
                }
            }
            level.next = next;
        }
    }

    // Write a leaf under the current prefix. Defer unstyled text so parser
    // token boundaries alone do not split runs.
    pub(super) fn emit(&mut self, span: impl Into<Span>, scopes: Scopes) {
        let span = span.into();
        if span.start < span.end && !scopes.is_empty() {
            debug_assert!(self.cursor <= span.start, "{} > {:?}", self.cursor, span);
            self.advance(span.start, &[]);
            self.advance(span.end, scopes);
        }
    }

    // A single-line code span with a stable parent has exactly two
    // delimiters and a body. It can bypass the field stack entirely.
    pub(super) fn try_delimited(
        &mut self,
        open: Span,
        close: Span,
        scope: Scopes,
        marker: Scopes,
    ) -> bool {
        if memchr::memchr2(
            b'\r',
            b'\n',
            &self.source.as_bytes()[open.end as usize..close.start as usize],
        )
        .is_some()
        {
            return false;
        }
        self.advance(open.start, &[]);
        if self.next() <= self.cursor {
            self.refresh();
        }
        if self.next() < close.end {
            return false;
        }
        self.builder.enter_scopes(scope);
        self.builder.push_scoped_run(open, marker);
        if open.end < close.start {
            self.builder
                .push_scoped_run((open.end..close.start).into(), &[]);
        }
        self.builder.push_scoped_run(close, marker);
        self.builder.leave_scopes(scope.len());
        self.cursor = close.end;
        true
    }

    #[inline]
    fn advance(&mut self, end: u32, suffix: Scopes) {
        while self.cursor < end {
            if self.next() <= self.cursor {
                self.refresh();
            }
            let stop = end.min(self.next());
            let mut start = self.cursor;
            let mut bytes = &self.source.as_bytes()[start as usize..stop as usize];
            while let Some(offset) = memchr::memchr2(b'\r', b'\n', bytes) {
                let at = start + offset as u32;
                if start < at {
                    self.builder.push_scoped_run((start..at).into(), suffix);
                }
                start = at + 1;
                bytes = &bytes[offset + 1..];
            }
            if start < stop {
                self.builder.push_scoped_run((start..stop).into(), suffix);
            }
            self.cursor = stop;
        }
    }

    pub(super) fn finish(mut self) -> Result<VscodeSyntax, InvalidOutput> {
        debug_assert!(self.levels.is_empty());
        self.advance(self.source.len() as u32, &[]);
        self.builder.finish(self.source)
    }
}
