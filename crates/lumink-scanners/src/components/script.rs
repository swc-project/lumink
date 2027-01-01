//! Svelte adds a language scope to the opening tag and marks the dollar
//! prefix of store references and runes within JavaScript and TypeScript.

use std::ops::Range;

use super::{Fragment, Part};
use crate::projection::Sink;

// The language scope begins before the first attribute. Restrict lookahead
// to this tag even when a quote or closing bracket is missing.
pub(super) fn language(tail: &str) -> Option<&str> {
    let end = memchr::memchr2(b'<', b'>', tail.as_bytes()).unwrap_or(tail.len());
    let mut attrs = &tail[..end];
    let mut mime = None;
    while let Some((key, rest)) = attrs.split_once('=') {
        let name = key.split_ascii_whitespace().next_back();
        let rest = rest.trim_ascii_start();
        let value;
        (value, attrs) = match rest.as_bytes().first() {
            Some(&q @ (b'"' | b'\'')) => rest[1..].split_once(q as char)?,
            _ => rest.split_once(char::is_whitespace).unwrap_or((rest, "")),
        };
        match name {
            Some("lang") => return Some(value),
            Some("type") if mime.is_none() => mime = Some(value),
            _ => {}
        }
    }
    mime
}

fn prefix_len(word: &str) -> usize {
    let tail = &word[1..];
    if tail.starts_with("$props") || tail.starts_with("$restProps") || tail.starts_with("$slots") {
        return 2;
    }
    usize::from(tail.starts_with(|ch: char| ch == '_' || ch.is_alphabetic()))
}

pub(super) struct Script<'s, 'out, S> {
    source: &'s str,
    sink: &'out mut S,
    prefix_end: usize,
}

impl<'s, 'out, S> Script<'s, 'out, S> {
    pub(super) fn new(source: &'s str, sink: &'out mut S) -> Self {
        Self {
            source,
            sink,
            prefix_end: 0,
        }
    }
}

impl<'s, S: Sink<Part<'s>>> Sink<Fragment<'s>> for Script<'s, '_, S> {
    const SCOPES: bool = S::SCOPES;

    fn token(&mut self, part: Fragment<'s>, mut range: Range<usize>) {
        if S::SCOPES
            && self.source.as_bytes().get(range.start) == Some(&b'$')
            && part.is_reference()
        {
            // A dotted call emits both the full path and its receiver.
            if range.start >= self.prefix_end {
                self.prefix_end = range.start + prefix_len(&self.source[range.clone()]);
                self.sink.token(Part::Dollar, range.start..self.prefix_end);
            }
            range.start = self.prefix_end;
        }
        self.sink.token(Part::Markup(part), range);
    }

    fn open(&mut self, part: Fragment<'s>, start: usize) {
        self.sink.open(Part::Markup(part), start);
    }

    fn close(&mut self, end: usize) {
        self.sink.close(end);
    }

    fn embedded(&mut self, language: &'static str, range: Range<usize>) {
        self.sink.embedded(language, range);
    }
}
