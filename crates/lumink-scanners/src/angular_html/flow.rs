//! A block opens in text, spans any number of HTML elements, and closes in
//! text. No call into the HTML scanner is nested inside another one.

use super::{Context, Part, Sink, expression, markup, spaces};
use crate::{ascii, code};

#[derive(Default)]
pub(super) struct Blocks {
    depth: usize,
    literal: usize,
}

// Each active block adds two parent scopes to every descendant.
const MAX_BLOCKS: usize = 64;

impl Blocks {
    pub(super) fn consume<'s>(
        &mut self,
        source: &'s str,
        at: usize,
        sink: &mut impl Sink<Part<'s>>,
    ) -> Option<usize> {
        // Keep literal brace groups (including plural/select forms) from
        // stealing a control block's closing brace.
        match source.as_bytes()[at] {
            b'{' if self.depth != 0 => self.literal += 1,
            b'}' if self.literal != 0 => self.literal -= 1,
            b'}' if self.depth != 0 => {
                self.depth -= 1;
                sink.close(at);
                sink.token(Part::Brace, at..at + 1);
                sink.close(at + 1);
                return Some(at + 1);
            }
            b'@' if self.literal == 0 && self.depth < MAX_BLOCKS => {
                return self.start(source, at, sink);
            }
            _ => {}
        }
        None
    }

    fn start<'s>(
        &mut self,
        source: &'s str,
        at: usize,
        sink: &mut impl Sink<Part<'s>>,
    ) -> Option<usize> {
        let bytes = source.as_bytes();
        if at != 0 && (bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_') {
            return None;
        }
        let first = at + 1 + ascii::word_len(&bytes[at + 1..]);
        let mut end = first;
        let mut next = spaces(bytes, end);
        let mut keyword = &source[at + 1..end];
        if keyword == "let" && next > end {
            return declaration(source, at, next, sink);
        }
        if keyword == "else" && bytes[next..].starts_with(b"if") {
            keyword = "if";
            end = next + 2;
            next = spaces(bytes, end);
        }
        let has_header = bytes.get(next) == Some(&b'(');
        let context = match (keyword, bytes.get(next)) {
            ("if" | "switch" | "case", Some(b'(')) => Context::Condition,
            ("for", Some(b'(')) => Context::Loop,
            ("defer" | "placeholder" | "loading", Some(b'(' | b'{')) => Context::Deferred,
            ("else" | "empty" | "error" | "default", Some(b'{')) => Context::Condition,
            _ => return None,
        };

        sink.open(Part::Block, at);
        sink.token(Part::Transition, at..at + 1);
        // TextMate treats "else if" as one kind, Zed captures both words.
        sink.token(Part::BlockKind, at + 1..end);
        sink.token(Part::Control, at + 1..first);
        if first < end {
            sink.token(Part::Control, end - 2..end);
        }
        if has_header {
            let stop = markup::balanced_end(source, next);
            let inner = stop - usize::from(bytes[stop - 1] == b')');
            sink.token(Part::Round, next..next + 1);
            expression(source, next + 1..inner, context, sink);
            sink.token(Part::Round, inner..stop);
            next = spaces(bytes, stop);
        }
        if bytes.get(next) != Some(&b'{') {
            sink.close(next);
            return Some(next);
        }
        sink.token(Part::Brace, next..next + 1);
        sink.open(Part::Body, next + 1);
        self.depth += 1;
        Some(next + 1)
    }

    pub(super) fn finish<'s>(self, sink: &mut impl Sink<Part<'s>>, end: usize) {
        for _ in 0..self.depth {
            sink.close(end);
            sink.close(end);
        }
    }
}

fn declaration<'s>(
    source: &'s str,
    at: usize,
    name: usize,
    sink: &mut impl Sink<Part<'s>>,
) -> Option<usize> {
    let bytes = source.as_bytes();
    if !source[name..].starts_with(|c: char| c == '$' || c == '_' || unicode_ident::is_xid_start(c))
    {
        return None;
    }
    let name_end = code::ident_end(source, name, b"$");
    let equals = spaces(bytes, name_end);
    if bytes.get(equals) != Some(&b'=') {
        return None;
    }
    let start = spaces(bytes, equals + 1);
    let stop = expression::end(source, start, b";");
    let end = stop + usize::from(bytes.get(stop) == Some(&b';'));
    sink.token(Part::Declaration, at..end);
    sink.token(Part::LetTransition, at..at + 1);
    sink.token(Part::LetKeyword, at + 1..at + 4);
    sink.token(Part::Local, name..name_end);
    sink.token(Part::Assignment, equals..equals + 1);
    expression(source, start..stop, Context::Initializer, sink);
    sink.token(Part::Terminator, stop..end);
    Some(end)
}
