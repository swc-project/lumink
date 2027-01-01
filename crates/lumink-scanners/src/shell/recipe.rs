//! Pass a command to the existing shell grammar. Recipe languages can replace
//! selected spans before scanning, without splitting quotes or substitutions.

use std::ops::Range;

use super::{Kind, Part, ShellDialect, scan, vscode, zed};
use crate::projection::{Scopes, Sink};

#[derive(Clone, Copy)]
pub(crate) struct Fragment(ShellDialect, Part);

impl Fragment {
    pub(crate) fn zed(self) -> Option<Kind> {
        zed(self.0, self.1)
    }

    pub(crate) fn vscode(self) -> Scopes {
        vscode(self.0, self.1)
    }
}

pub(crate) fn script<P>(
    lang: ShellDialect,
    source: &str,
    range: Range<usize>,
    sink: &mut impl Sink<P>,
    wrap: impl Fn(Fragment) -> P,
) {
    let mut inner = sink.region(range.start, |part| wrap(Fragment(lang, part)));
    scan(lang, &source[range], &mut inner);
}

/// Edits are ordered, disjoint and expressed in original byte offsets.
// Each host only constructs a subset of the edit kinds.
#[cfg_attr(not(feature = "all"), allow(dead_code))]
pub(crate) enum Edit {
    /// A template expression or Make expansion occupying one shell word part.
    Hole(Range<usize>),
    /// Make passes a doubled dollar sign through to the shell as one dollar.
    Dollar(usize),
    /// Indentation or a line prefix removed by the host.
    Strip(Range<usize>),
    /// Strip a host continuation, then emit its original comment or escape.
    Remove(Range<usize>),
}

impl Edit {
    fn range(&self) -> Range<usize> {
        match self {
            Self::Hole(r) | Self::Strip(r) | Self::Remove(r) => r.clone(),
            Self::Dollar(at) => *at..*at + 2,
        }
    }
}

/// A copied byte maps back to itself. A substitution occupies one byte,
/// so no shell role can begin or end inside the original expression.
/// Start and end offsets map separately where indentation was stripped.
struct View {
    text: String,
    starts: Vec<u32>,
    ends: Vec<u32>,
}

impl View {
    fn build(source: &str, range: Range<usize>, edits: &[Edit]) -> Self {
        let mut view = Self {
            text: String::with_capacity(range.len()),
            starts: Vec::with_capacity(range.len()),
            ends: Vec::with_capacity(range.len()),
        };
        let mut start = range.start;
        for edit in edits {
            let r = edit.range();
            debug_assert!(start <= r.start && !r.is_empty() && r.end <= range.end);
            view.copy(source, start..r.start);
            start = r.end;
            let ch = match edit {
                Edit::Hole(_) => 'x',
                Edit::Dollar(_) => '$',
                Edit::Strip(_) | Edit::Remove(_) => continue,
            };
            view.text.push(ch);
            view.starts.push(r.start as u32);
            view.ends.push(r.end as u32);
        }
        view.copy(source, start..range.end);
        view
    }

    fn copy(&mut self, source: &str, r: Range<usize>) {
        self.text.push_str(&source[r.clone()]);
        self.starts.extend(r.start as u32..r.end as u32);
        self.ends
            .extend((r.start as u32..r.end as u32).map(|at| at + 1));
    }

    fn start(&self, pos: usize) -> usize {
        self.starts
            .get(pos)
            .or(self.ends.last())
            .copied()
            .unwrap_or(0) as usize
    }

    fn end(&self, pos: usize) -> usize {
        if pos == 0 {
            return self.start(pos);
        }
        self.ends[pos - 1] as usize
    }
}

struct Script<'a, S, W, F> {
    view: &'a View,
    pending: &'a [Edit],
    cursor: usize,
    sink: &'a mut S,
    wrap: W,
    insert: F,
    lang: ShellDialect,
}

impl<S, W, F: FnMut(Range<usize>, &mut S)> Script<'_, S, W, F> {
    // Wait for all shell parents at the same start before inserting the host.
    fn before(&mut self, pos: usize) {
        self.cursor = pos;
        while let Some((edit, rest)) = self.pending.split_first() {
            let r = edit.range();
            if r.start >= pos {
                break;
            }
            if !matches!(edit, Edit::Strip(_)) {
                (self.insert)(r, self.sink);
            }
            self.pending = rest;
        }
    }
}

impl<P, S: Sink<P>, W: Fn(Fragment) -> P, F: FnMut(Range<usize>, &mut S)> Sink<Part>
    for Script<'_, S, W, F>
{
    const SCOPES: bool = S::SCOPES;

    fn token(&mut self, part: Part, r: Range<usize>) {
        if r.is_empty() {
            return;
        }
        let start = self.view.start(r.start);
        self.before(start);
        let end = self.view.end(r.end);
        // Do not expose classifications inferred just from the placeholder.
        if matches!(self.pending.first(), Some(Edit::Hole(h)) if h.start == start && h.end == end) {
            return;
        }
        self.sink
            .token((self.wrap)(Fragment(self.lang, part)), start..end);
    }

    fn open(&mut self, part: Part, pos: usize) {
        let start = self.view.start(pos);
        self.before(start);
        self.sink
            .open((self.wrap)(Fragment(self.lang, part)), start);
    }

    fn close(&mut self, pos: usize) {
        // An empty scope can open just after a removed continuation. Its
        // mapped end must not precede that start or any nested events.
        let end = self.view.end(pos).max(self.cursor);
        self.before(end);
        self.sink.close(end);
    }
}

pub(crate) fn script_with<P, S: Sink<P>>(
    lang: ShellDialect,
    source: &str,
    range: Range<usize>,
    sink: &mut S,
    wrap: impl Fn(Fragment) -> P,
    edits: &[Edit],
    insert: impl FnMut(Range<usize>, &mut S),
) {
    if edits.is_empty() {
        return script(lang, source, range, sink, wrap);
    }
    let view = View::build(source, range.clone(), edits);
    let mut script = Script {
        view: &view,
        pending: edits,
        cursor: range.start,
        sink,
        wrap,
        insert,
        lang,
    };
    scan(lang, &view.text, &mut script);
    script.before(range.end);
}
