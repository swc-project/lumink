//! Mustache treats the contents of a tag as a name, never a helper call.
//! Section scopes may straddle HTML in document text. Tags in an attribute
//! must stay inside the host's attribute layer, even for incomplete input.

use std::ops::Range;

use memchr::memmem;

use super::{Part, Tag, spaces};
use crate::{
    html::{self, Token},
    markup::{self, Place, Visitor},
    projection::Sink,
};

#[derive(Clone, Copy)]
struct Delimiters<'s> {
    left: &'s str,
    right: &'s str,
}

impl<'s> Delimiters<'s> {
    fn parse(text: &'s str) -> Option<Self> {
        let spec = text.strip_prefix('=')?.strip_suffix('=')?;
        let mut words = spec.split_ascii_whitespace();
        let left = words.next()?;
        let right = words.next()?;
        (words.next().is_none() && !spec.contains('=')).then_some(Self { left, right })
    }
}

const SECTION_LIMIT: usize = 64;

pub(super) fn scan<'s>(source: &'s str, sink: &mut impl Sink<Part<'s>>) {
    let mut state = State {
        source,
        sink,
        delimiters: Delimiters {
            left: "{{",
            right: "}}",
        },
        next: 0,
        sections: 0,
        html_depth: 0,
        covered: 0,
    };
    html::document(source, &mut state);
    state.text_until(source.len());
    for _ in 0..state.sections.min(SECTION_LIMIT) {
        state.sink.close(source.len());
    }
}

struct State<'s, 'a, S> {
    source: &'s str,
    sink: &'a mut S,
    delimiters: Delimiters<'s>,
    next: usize,
    sections: usize,
    html_depth: usize,
    covered: usize,
}

impl<'s, S: Sink<Part<'s>>> Sink<Token<'s>> for State<'s, '_, S> {
    const SCOPES: bool = S::SCOPES;

    fn token(&mut self, token: Token<'s>, range: Range<usize>) {
        self.text_until(range.start);
        self.covered = self.covered.max(range.end);
        self.sink.token(Part::Html(token.into()), range);
    }

    fn open(&mut self, token: Token<'s>, start: usize) {
        self.text_until(start);
        self.html_depth += 1;
        self.sink.open(Part::Html(token.into()), start);
    }

    fn close(&mut self, end: usize) {
        self.html_depth -= 1;
        self.covered = self.covered.max(end);
        self.sink.close(end);
    }
}

impl<'s, S: Sink<Part<'s>>> Visitor<'s> for State<'s, '_, S> {
    fn triggers(&self) -> &[u8] {
        &self.delimiters.left.as_bytes()[..1]
    }

    fn body(&mut self, tag: &'s str, lang: Option<&'s str>, range: Range<usize>) {
        markup::element_body(self.source, tag, lang, range, self.sink, Part::Html);
    }

    fn inject(&mut self, at: usize, place: Place<'s>) -> Option<usize> {
        let left = self.delimiters.left;
        let source = self.source;
        // Resume a substring search only when we have passed its last match.
        // This also handles long, self-overlapping user-defined delimiters.
        if at < self.next || source.as_bytes()[at] != left.as_bytes()[0] {
            return None;
        }
        if !source[at..].starts_with(left) {
            self.next = memmem::find(&source.as_bytes()[at + 1..], left.as_bytes())
                .map_or(source.len(), |n| at + 1 + n);
            return None;
        }

        self.text_until(at);
        let end = self.tag(at, place == Place::Text);
        self.covered = end;
        Some(end)
    }
}

impl<'s, S: Sink<Part<'s>>> State<'s, '_, S> {
    // Mustache wraps text between HTML tags in the enclosing section.
    // Known-range parents (e.g. entities) can arrive before their children.
    fn text_until(&mut self, end: usize) {
        if self.sections > 0 && self.html_depth == 0 && self.covered < end {
            self.sink.token(Part::SectionText, self.covered..end);
        }
    }

    fn tag(&mut self, at: usize, text: bool) -> usize {
        let Delimiters { left, right } = self.delimiters;
        let source = self.source;
        let sink = &mut *self.sink;
        let begin = at + left.len();
        let mut close = memmem::find(&source.as_bytes()[begin..], right.as_bytes())
            .map_or(source.len(), |n| begin + n);
        let triple = source[begin..].starts_with('{');
        if triple && source[close..].starts_with('}') && source[close + 1..].starts_with(right) {
            close += 1;
        }
        let end = if close == source.len() {
            close
        } else {
            close + right.len()
        };
        let start = spaces(&source.as_bytes()[..close], begin);
        let body = source[start..close].trim_ascii_end();
        let tag = match body.as_bytes().first() {
            Some(b'!') => {
                sink.token(Part::Comment, at..end);
                return end;
            }
            Some(b'#' | b'^' | b'<' | b'$') => Tag::Start,
            Some(b'/') => Tag::End,
            Some(b'>') => Tag::Partial,
            Some(b'=') => Tag::SetDelimiters,
            _ => Tag::Inline,
        };
        let opening = text && tag == Tag::Start && close < end;
        let closing = text && tag == Tag::End && self.sections != 0;
        if opening {
            self.sections += 1;
        }
        let scoped = (opening || closing) && self.sections <= SECTION_LIMIT;
        if !closing || !scoped {
            sink.open(Part::Statement(tag), at);
        }
        sink.token(Part::Brace, at..begin);
        match tag {
            Tag::SetDelimiters => {
                if let Some(delimiters) = Delimiters::parse(body) {
                    self.delimiters = delimiters;
                }
            }
            Tag::Start | Tag::End | Tag::Partial => {
                sink.token(Part::Sigil, start..start + 1);
                if tag != Tag::Partial {
                    let name = spaces(&source.as_bytes()[..close], start + 1);
                    sink.token(Part::SectionName, name..(start + body.len()).max(name));
                }
            }
            _ => {
                let mut name = start;
                let mut limit = start + body.len();
                if triple && !body.is_empty() {
                    name += 1;
                    if body.ends_with('}') {
                        limit -= 1;
                    }
                } else if body.starts_with('&') {
                    sink.token(Part::Sigil, name..name + 1);
                    name += 1;
                }
                path(source, name, limit, sink);
            }
        }
        sink.token(Part::Brace, close..end);
        if !opening || !scoped {
            sink.close(end);
        }
        if closing {
            self.sections -= 1;
        }
        end
    }
}

fn path<'s>(source: &'s str, start: usize, end: usize, sink: &mut impl Sink<Part<'s>>) {
    let mut at = spaces(&source.as_bytes()[..end], start);
    let path = source[at..end].trim_ascii_end();
    let dotted = path.contains('.');
    for segment in path.split('.') {
        let next = at + segment.len();
        if !segment.is_empty() {
            sink.token(Part::Variable, at..next);
            if dotted {
                sink.token(Part::Property, at..next);
            }
        }
        if source.as_bytes().get(next) == Some(&b'.') && next < end {
            sink.token(Part::Dot, next..next + 1);
        }
        at = next + 1;
    }
}
