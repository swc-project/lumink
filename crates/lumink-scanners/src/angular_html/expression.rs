//! Keep one TypeScript expression reader. Only the grammar of the surrounding
//! clause and Angular's pipe operator change how its tokens are projected.

use std::ops::Range;

use super::{Part, Sink, markup, spaces};
use crate::{ascii, code};

const MAX_DEPTH: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Context {
    Binding,
    Structural,
    Condition,
    Loop,
    Deferred,
    Initializer,
}

/// Find a template delimiter outside literals and balanced subexpressions.
/// A closing tag also ends incomplete text interpolations and declarations.
pub(super) fn end(source: &str, mut at: usize, delimiter: &[u8]) -> usize {
    let bytes = source.as_bytes();
    while at < bytes.len() {
        let tail = &bytes[at..];
        if tail.starts_with(delimiter)
            || tail.starts_with(b"</")
            || (delimiter == b";" && tail[0] == b'}')
        {
            break;
        }
        at = match bytes[at] {
            b'{' | b'(' | b'[' => markup::balanced_end(source, at),
            b'\'' | b'"' | b'`' => markup::quoted_end(source, at),
            b'/' if tail.starts_with(b"//") => at + ascii::line_end(tail),
            b'/' if tail.starts_with(b"/*") => code::block_comment_end(bytes, at, false),
            _ => at + 1,
        };
    }
    at
}

pub(super) fn expression<'s>(
    source: &'s str,
    mut range: Range<usize>,
    context: Context,
    sink: &mut impl Sink<Part<'s>>,
) {
    if range.is_empty() {
        return;
    }
    let layer = match context {
        Context::Binding | Context::Structural => Part::Expression,
        Context::Initializer => Part::Initializer,
        Context::Condition | Context::Loop | Context::Deferred => Part::Header,
    };
    sink.token(layer, range.clone());
    if context == Context::Loop {
        let text = &source[..range.end];
        let name = spaces(text.as_bytes(), range.start);
        let stop = code::ident_end(text, name, b"$");
        let of = spaces(text.as_bytes(), stop);
        if stop > name && &source[of..code::ident_end(text, of, b"$")] == "of" {
            sink.token(Part::Local, name..stop);
            sink.token(Part::Of, of..of + 2);
            range.start = of + 2;
        }
    }
    let mut visitor = Expression {
        source: &source[..range.end],
        sink,
        context,
        state: State::default(),
        parents: Vec::new(),
    };
    let end = range.end;
    markup::ts_expression(source, range, &mut visitor, std::convert::identity);
    visitor.finish_arrays(end);
}

struct Expression<'s, 'out, S> {
    source: &'s str,
    sink: &'out mut S,
    context: Context,
    state: State<'s>,
    parents: Vec<State<'s>>,
}

// Template strings and their substitutions can contain unfinished brackets.
// A closer in a nested expression must never consume a parent array or '?'.
#[derive(Default)]
struct State<'s> {
    depth: usize,
    previous: &'s str,
    arrays: usize,
    questions: Vec<usize>,
}

impl<'s, S: Sink<Part<'s>>> Expression<'s, '_, S> {
    fn finish_arrays(&mut self, end: usize) {
        for _ in 0..self.state.arrays.min(MAX_DEPTH) {
            self.sink.close(end);
        }
    }
}

impl<'s, S: Sink<Part<'s>>> Sink<markup::Fragment<'s>> for Expression<'s, '_, S> {
    const SCOPES: bool = S::SCOPES;

    fn token(&mut self, part: markup::Fragment<'s>, range: Range<usize>) {
        let state = &mut self.state;
        let text = &self.source[range.clone()];
        let member = matches!(state.previous, "." | "?.");
        let clause = state.previous == ";";
        let end = range.end;
        let role = match text {
            "|" => Part::Pipe,
            _ if state.previous == "|"
                && text.starts_with(|c: char| {
                    c == '_' || c == '$' || unicode_ident::is_xid_start(c)
                }) =>
            {
                Part::PipeName
            }
            "?." => Part::Optional,
            _ if member && self.source.as_bytes().get(range.end) == Some(&b'.') => {
                Part::MemberObject
            }
            "true" | "false" if !member => Part::Boolean(text == "true"),
            // TypeScript primitive type names are ordinary identifiers in
            // Angular expressions, which have no type annotations.
            "number" | "string" | "boolean" | "bigint" | "any" | "unknown" | "never" if !member => {
                Part::Identifier
            }
            "(" | "[" | "{" => {
                state.depth += 1;
                if text == "[" {
                    state.arrays += 1;
                    if state.arrays <= MAX_DEPTH {
                        self.sink.open(Part::Array, range.start);
                    }
                }
                if text == "{" {
                    Part::ObjectBrace
                } else {
                    Part::Html(part)
                }
            }
            "}" if part.is_substitution_end() => Part::Html(part),
            ")" | "]" | "}" => {
                state.depth = state.depth.saturating_sub(1);
                while state.questions.last().is_some_and(|&d| d > state.depth) {
                    state.questions.pop();
                }
                if text == "}" {
                    Part::ObjectBrace
                } else {
                    Part::Html(part)
                }
            }
            // A pipe argument or object property also uses a colon. Only
            // consume a pending '?' at the same expression depth.
            "?" => {
                if state.questions.len() < MAX_DEPTH {
                    state.questions.push(state.depth);
                }
                Part::Conditional
            }
            ":" if state.questions.last() == Some(&state.depth) => {
                state.questions.pop();
                Part::Conditional
            }
            ":" => Part::Colon,
            _ if state.depth != 0 || member || !self.parents.is_empty() => Part::Html(part),
            "track" if self.context == Context::Loop && clause => Part::Track,
            "let" if self.context == Context::Loop && clause => Part::Let,
            "as" if self.context == Context::Condition && clause => Part::Contextual(text),
            "on" | "when" | "prefetch" | "hydrate" | "after" | "minimum"
                if self.context == Context::Deferred =>
            {
                Part::Contextual(text)
            }
            "let" | "of" | "as" | "else" | "then" | "context"
                if self.context == Context::Structural =>
            {
                Part::Contextual(text)
            }
            _ => Part::Html(part),
        };
        state.previous = text;
        self.sink.token(role, range);
        if text == "]" && state.arrays != 0 {
            if state.arrays <= MAX_DEPTH {
                self.sink.close(end);
            }
            state.arrays -= 1;
        }
    }

    fn open(&mut self, part: markup::Fragment<'s>, at: usize) {
        self.parents.push(std::mem::take(&mut self.state));
        self.sink.open(Part::Html(part), at);
    }

    fn close(&mut self, end: usize) {
        self.finish_arrays(end);
        self.state = self.parents.pop().expect("unmatched template boundary");
        self.state.previous = "";
        self.sink.close(end);
    }
}
