use std::ops::Range;

use memchr::{memchr, memmem};

use super::{Liquid, Part};
use crate::{ascii, code, markup, projection::Sink};

pub(super) fn scan<'s>(_: Liquid, source: &'s str, sink: &mut impl Sink<Part<'s>>) {
    let bytes = source.as_bytes();
    markup::scan(source, sink, Part::Html, b"{", |at, _, sink| {
        if !matches!(&bytes[at..], [b'{', b'{' | b'%', ..]) {
            return None;
        }
        let mut scanner = Scanner {
            source,
            bytes,
            sink,
        };
        Some(scanner.template(at))
    });
}

pub(super) struct Scanner<'s, 'o, S> {
    pub(super) source: &'s str,
    pub(super) bytes: &'s [u8],
    pub(super) sink: &'o mut S,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Position {
    Value,
    Member,
    Filter,
    Argument,
}

pub(super) fn skip(bytes: &[u8], mut at: usize) -> usize {
    while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
        at += 1;
    }
    at
}

impl<'s, S: Sink<Part<'s>>> Scanner<'s, '_, S> {
    // Liquid's tokenizer bounds an expression before lexing its arguments
    // (Shopify/liquid, lib/liquid/tokenizer.rb). A missing quote must not
    // extend its string into the next HTML element or template statement.
    pub(super) fn ordinary(&mut self, start: usize) -> usize {
        let b = self.bytes;
        let output = b[start + 1] == b'{';
        let body = start + 2 + usize::from(b.get(start + 2) == Some(&b'-'));
        let marker = if output { b"}}" } else { b"%}" };
        let (end, after) = match memmem::find(&b[body..], marker) {
            Some(n) => {
                let at = body + n;
                (at - usize::from(n != 0 && b[at - 1] == b'-'), at + 2)
            }
            None => (b.len(), b.len()),
        };
        let first = skip(&b[..end], body);
        let inline = !output && b.get(first) == Some(&b'#');
        if inline {
            self.sink.token(Part::InlineComment, start..after);
        }
        self.sink
            .token(if output { Part::Object } else { Part::Tag }, start..after);
        self.sink.token(Part::Begin, start..body);
        if output {
            self.expression(first..end, "");
        } else if inline {
            self.sink.token(Part::CommentText, first..end);
        } else {
            self.statement(body..end, first, true);
        }
        self.sink.token(Part::End, end..after);
        after
    }

    fn statement(&mut self, span: Range<usize>, first: usize, tagged: bool) {
        let last = first + ascii::word_len(&self.bytes[first..span.end]);
        let name = &self.source[first..last];
        self.sink.token(Part::Statement(name), span.clone());
        self.sink.token(Part::TagName(name), first..last);
        if tagged && name == "liquid" {
            self.lines(last..span.end);
        } else {
            self.expression(last..span.end, name);
        }
    }

    // A liquid block elides the individual tag delimiters. Comments and
    // statements end on the physical line, including CR-only input.
    fn lines(&mut self, span: Range<usize>) {
        let mut comments = 0usize;
        let b = &self.bytes[..span.end];
        let mut start = span.start;
        while start < span.end {
            let end = start + ascii::line_end(&b[start..]);
            let next = match &b[end..] {
                [b'\r', b'\n', ..] => end + 2,
                [] => end,
                _ => end + 1,
            };
            let at = start + ascii::skip_spaces(&b[start..end]);
            let word = &self.source[at..at + ascii::word_len(&b[at..end])];
            if word == "comment" {
                if comments == 0 {
                    self.sink.open(Part::Comment, start);
                }
                comments += 1;
            } else if comments != 0 {
                if word == "endcomment" {
                    comments -= 1;
                    if comments == 0 {
                        self.sink.close(end);
                    }
                }
            } else if at < end && b[at] == b'#' {
                if S::SCOPES {
                    self.sink.token(Part::CommentText, start..end);
                } else {
                    self.sink.token(Part::InlineComment, at..next);
                }
            } else if at < end {
                self.statement(start..end, at, false);
            }
            start = next;
        }
        if comments != 0 {
            self.sink.close(span.end);
        }
    }

    fn expression(&mut self, span: Range<usize>, tag: &str) {
        use Position::*;
        let mut position = Value;
        let mut groups = [0; 32];
        let mut depth = 0;
        let b = &self.bytes[..span.end];
        let mut at = span.start;
        while let Some(&c) = b.get(at) {
            if c.is_ascii_whitespace() {
                at += 1;
                continue;
            }

            let context = std::mem::replace(&mut position, Value);
            let start = at;
            let next = b.get(at + 1).copied();
            let part = match c {
                b'\'' | b'"' => {
                    let rest = &b[at + 1..];
                    let offset = memchr(c, rest);
                    at += 1 + offset.unwrap_or(rest.len());
                    at += usize::from(b.get(at) == Some(&c));
                    self.sink.token(Part::String(c), start..at);
                    continue;
                }
                b'(' | b'[' => {
                    if depth < groups.len() {
                        groups[depth] = c;
                        self.sink.open(Part::Group(c), at);
                    }
                    depth += 1;
                    Part::Bracket(c)
                }
                b')' | b']' => {
                    at += 1;
                    self.sink.token(Part::Bracket(c), start..at);
                    if depth > groups.len() {
                        depth -= 1;
                    } else if depth != 0
                        && matches!((groups[depth - 1], c), (b'(', b')') | (b'[', b']'))
                    {
                        self.sink.close(at);
                        depth -= 1;
                    }
                    continue;
                }
                b'.' if next == Some(b'.') => {
                    at += 1;
                    Part::Range
                }
                b'+' | b'-' | b'.' | b'0'..=b'9'
                    if c.is_ascii_digit() || next.is_some_and(|b| b.is_ascii_digit()) =>
                {
                    at += usize::from(matches!(c, b'+' | b'-'));
                    while b.get(at).is_some_and(u8::is_ascii_digit) {
                        at += 1;
                    }
                    if b.get(at) == Some(&b'.') && b.get(at + 1).is_some_and(u8::is_ascii_digit) {
                        at += 1;
                        while b.get(at).is_some_and(u8::is_ascii_digit) {
                            at += 1;
                        }
                    }
                    self.sink.token(Part::Number, start..at);
                    continue;
                }
                b'.' => {
                    position = Member;
                    Part::Lookup
                }
                b'|' => {
                    position = Filter;
                    Part::Pipe
                }
                b',' => Part::Comma,
                b':' => {
                    position = Argument;
                    Part::Colon
                }
                b'=' if next != Some(b'=') => Part::Operator,
                b'<' | b'>' | b'=' | b'!' => {
                    at += usize::from(next == Some(b'='));
                    Part::Compare
                }
                b'+' | b'-' | b'*' | b'/' | b'%' | b'^' => Part::Operator,
                _ if c.is_ascii_alphabetic() || c == b'_' || !c.is_ascii() => {
                    at = self.identifier(at..span.end, tag, context);
                    continue;
                }
                _ => {
                    at += 1;
                    continue;
                }
            };
            at += 1;
            self.sink.token(part, start..at);
        }
        for _ in 0..depth.min(groups.len()) {
            self.sink.close(span.end);
        }
    }

    fn identifier(&mut self, span: Range<usize>, tag: &str, position: Position) -> usize {
        let start = span.start;
        let end = code::ident_end(&self.source[..span.end], start, b"-?");
        if end == start {
            return ascii::next_char(self.source, start);
        }
        let word = &self.source[start..end];
        let colon = self.bytes.get(end) == Some(&b':');
        let repeat = matches!(tag, "for" | "tablerow");
        let role = match position {
            Position::Member => Part::Member,
            Position::Filter => Part::Filter,
            _ if colon && repeat && matches!(word, "limit" | "offset" | "cols") => Part::Modifier,
            _ if colon => Part::NamedArgument,
            _ => match word {
                "true" | "false" => Part::Boolean,
                "nil" | "null" | "blank" | "empty" => Part::Constant,
                "in" if repeat => Part::In,
                "reversed" if repeat => Part::Reversed,
                "and" | "or" | "contains" => Part::Logical,
                "as" | "with" if matches!(tag, "render" | "include") => Part::With,
                "for" if tag == "render" => Part::For,
                "by" if tag == "paginate" => Part::By,
                _ if position == Position::Argument => Part::Parameter(word),
                _ => Part::Variable(word),
            },
        };
        // TextMate includes the colon in a key or filter name. Zed captures
        // the identifier and colon separately, including both name roles.
        if matches!(role, Part::Filter | Part::Modifier | Part::NamedArgument) {
            self.sink.token(role, start..end + usize::from(colon));
            if matches!(role, Part::Filter) {
                self.sink.token(Part::Identifier, start..end);
                self.sink.token(Part::Call, start..end);
            } else {
                self.sink.token(Part::Key, start..end);
                self.sink.token(Part::Identifier, start..end);
            }
        } else {
            self.sink.token(role, start..end);
        }
        end
    }
}
