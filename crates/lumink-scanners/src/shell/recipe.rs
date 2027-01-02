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

    fn replacement(&self) -> Option<char> {
        match self {
            Self::Hole(_) => Some('x'),
            Self::Dollar(_) => Some('$'),
            Self::Strip(_) | Self::Remove(_) => None,
        }
    }

    fn removed(&self) -> usize {
        self.range().len() - usize::from(self.replacement().is_some())
    }
}

/// The shell sees a single byte for each substitution and no bytes for
/// stripped runs. Keep only the edited text, with offsets derived from the
/// ordered edits as the shell advances.
fn edited(source: &str, range: Range<usize>, edits: &[Edit]) -> String {
    let mut text = String::with_capacity(range.len());
    let mut start = range.start;
    for edit in edits {
        let r = edit.range();
        debug_assert!(start <= r.start && !r.is_empty() && r.end <= range.end);
        text.push_str(&source[start..r.start]);
        start = r.end;
        if let Some(ch) = edit.replacement() {
            text.push(ch);
        }
    }
    text.push_str(&source[start..range.end]);
    text
}

struct Script<'a, S, W, F> {
    offset: usize,
    len: usize,
    pending: &'a [Edit],
    sink: &'a mut S,
    wrap: W,
    insert: F,
    lang: ShellDialect,
}

impl<S, W, F: FnMut(Range<usize>, &mut S)> Script<'_, S, W, F> {
    fn consume(&mut self, edit: &Edit) {
        if !matches!(edit, Edit::Strip(_)) {
            (self.insert)(edit.range(), self.sink);
        }
    }

    fn next_edit(&self) -> Option<usize> {
        self.pending.first().map(|edit| edit.range().start)
    }

    #[inline]
    fn advance(&mut self, pos: usize, start: bool) -> usize {
        let at = self.offset + pos;
        if self.next_edit().is_none_or(|left| at < left) {
            return at;
        }
        self.advance_edits(at, start && pos < self.len)
    }

    // A stripped gap belongs before the next start but after the previous
    // end. Leave a substitution pending until all parents at its start open.
    fn advance_edits(&mut self, mut at: usize, after_gap: bool) -> usize {
        while let Some((edit, rest)) = self.pending.split_first() {
            let left = edit.range().start;
            if left > at || left == at && (!after_gap || edit.replacement().is_some()) {
                break;
            }
            let delta = edit.removed();
            self.offset += delta;
            at += delta;
            self.consume(edit);
            self.pending = rest;
        }
        at
    }

    // A complete token may span nested edits. Its end must not consume
    // them before the scanner emits the children.
    fn end(&self, pos: usize) -> usize {
        let mut at = self.offset + pos;
        for edit in self.pending {
            let r = edit.range();
            if r.start >= at {
                break;
            }
            at += edit.removed();
        }
        at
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
        let mut span = self.offset + r.start..self.offset + r.end;
        if self.next_edit().is_some_and(|left| left < span.end) {
            span.start = self.advance_edits(span.start, true);
            span.end = self.end(r.end);
            // Do not expose classifications inferred just from the placeholder.
            if matches!(self.pending.first(), Some(Edit::Hole(h)) if *h == span) {
                return;
            }
        }
        self.sink
            .token((self.wrap)(Fragment(self.lang, part)), span);
    }

    fn open(&mut self, part: Part, pos: usize) {
        let start = self.advance(pos, true);
        self.sink
            .open((self.wrap)(Fragment(self.lang, part)), start);
    }

    fn close(&mut self, pos: usize) {
        let end = self.advance(pos, false);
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
    let text = edited(source, range.clone(), edits);
    let mut script = Script {
        offset: range.start,
        len: text.len(),
        pending: edits,
        sink,
        wrap,
        insert,
        lang,
    };
    scan(lang, &text, &mut script);
    for edit in script.pending {
        script.consume(edit);
    }
}
