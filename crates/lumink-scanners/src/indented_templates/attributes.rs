//! A parenthesized list in Haml and an optionally wrapped list in Slim
//! both contain name/value pairs. Haml's brackets and braces instead contain
//! a Ruby object reference and a hash, respectively.

use super::{Haml, Part, Slim, scan::Scanner};
use crate::{ascii, code, projection::Sink, ruby_expr};

impl<'s, S: Sink<Part<'s>>> Scanner<'s, '_, S> {
    pub(super) fn attributes(&mut self, mut at: usize, end: &mut usize, indent: usize) -> usize {
        loop {
            let next = self.space(at);
            if self.language == Haml && next != at {
                return at;
            }
            let spaced = next != at;
            self.sink.token(Part::Space, at..next);
            at = next;
            match self.byte(at) {
                b'<' | b'>' | b'\''
                    if !spaced && (self.language == Slim || self.byte(at) != b'\'') =>
                {
                    self.sink.token(Part::Whitespace, at..at + 1);
                    at += 1;
                }
                b'[' | b'{' if self.language == Haml => at = self.ruby_list(at, end, indent),
                b'(' | b'[' | b'{' => at = self.list(at, end, indent),
                b'*' if self.language == Slim => at = self.splat(at, *end),
                _ if spaced => {
                    let Some(tail) = self.attribute(at, *end, false) else {
                        return at;
                    };
                    at = tail;
                }
                _ => return at,
            }
        }
    }

    fn ruby_list(&mut self, at: usize, end: &mut usize, indent: usize) -> usize {
        let open = self.byte(at);
        let close = if open == b'[' { b']' } else { b'}' };
        let next = self.next_line(*end);
        // Include the newline so an inner delimiter at the end of a line
        // cannot be mistaken for the outer close.
        let mut tail = ruby_expr::balanced_end(&self.source[..next], at);
        // Look at the next line only for an unfinished list. An aligned
        // closer is legal, but a new sibling starts a different expression.
        if tail > *end {
            let head = self.space(next);
            if head - next > indent || self.byte(head) == close {
                tail = ruby_expr::balanced_end(self.source, at);
            } else {
                tail = *end;
            }
        }
        if tail > *end {
            *end = self.line_end(tail);
        }
        let closed = self.byte(tail - 1) == close;
        self.sink.token(Part::List(open), at..tail);
        self.sink.token(Part::Open(open), at..at + 1);
        let body = at + 1..tail - usize::from(closed);
        if open == b'[' {
            ruby_expr::scan(self.source, body, self.sink, Part::Reference);
        } else {
            self.ruby(body);
        }
        if closed {
            self.sink.token(Part::Close(close), tail - 1..tail);
        }
        tail
    }

    fn list(&mut self, mut at: usize, end: &mut usize, indent: usize) -> usize {
        let open = self.byte(at);
        let close = match open {
            b'(' => b')',
            b'[' => b']',
            _ => b'}',
        };
        self.sink.open(Part::List(open), at);
        self.sink.token(Part::Open(open), at..at + 1);
        at += 1;
        loop {
            at = self.space(at);
            if at == *end {
                let next = self.next_line(at);
                let head = self.space(next);
                if next == at
                    || (head - next <= indent
                        && self.byte(head) != close
                        && !matches!(self.byte(head), b'\r' | b'\n'))
                {
                    break;
                }
                at = head;
                *end = self.line_end(at);
                continue;
            }
            if self.byte(at) == close {
                self.sink.token(Part::Close(close), at..at + 1);
                at += 1;
                break;
            }
            at = if self.language == Slim && self.byte(at) == b'*' {
                self.splat(at, *end)
            } else {
                self.attribute(at, *end, true)
                    .unwrap_or_else(|| ascii::next_char(self.source, at))
            };
        }
        self.sink.close(at);
        at
    }

    fn attribute(&mut self, at: usize, end: usize, wrapped: bool) -> Option<usize> {
        let name = code::ident_end(self.source, at, b"-:@#.");
        if at == name {
            return None;
        }
        let equal = self.space(name);
        if self.byte(equal) != b'=' {
            // Without brackets a bare word begins the element's text.
            if !wrapped {
                return None;
            }
            self.sink.token(Part::Attribute, at..name);
            self.sink.token(Part::Name, at..name);
            return Some(name);
        }
        let raw = self.language == Slim && self.byte(equal + 1) == b'=';
        let value = self.space(equal + 1 + usize::from(raw));
        self.sink.open(Part::Attribute, at);
        self.sink.token(Part::Name, at..name);
        self.sink.token(Part::Assign, name..value);
        let tail = if matches!(self.byte(value), b'"' | b'\'') {
            self.quoted(value, end)
        } else {
            let tail = self.value_end(value, end);
            let range = value..tail;
            match (self.language, &self.source[range.clone()]) {
                (Haml, _) => ruby_expr::scan(self.source, range, self.sink, Part::Reference),
                (Slim, "true" | "false") => self
                    .sink
                    .token(Part::AttributeConstant(ruby_expr::Fragment::Boolean), range),
                (Slim, "nil") => self
                    .sink
                    .token(Part::AttributeConstant(ruby_expr::Fragment::Nil), range),
                (Slim, _) => {
                    self.sink.token(Part::Value { wrapped }, range.clone());
                    self.ruby(range);
                }
            }
            tail
        };
        self.sink.close(tail);
        Some(tail)
    }

    fn splat(&mut self, at: usize, end: usize) -> usize {
        let tail = self.value_end(at + 1, end);
        self.sink.token(Part::Splat, at..tail);
        self.sink.token(Part::SplatMark, at..at + 1);
        self.ruby(at + 1..tail);
        tail
    }

    // Attribute expressions may contain whitespace inside calls and
    // subscripts. Leave the delimiter of the enclosing list for its owner.
    fn value_end(&self, mut at: usize, end: usize) -> usize {
        let source = &self.source[..end];
        while at < end {
            match self.byte(at) {
                b'(' | b'{' | b'[' => at = ruby_expr::balanced_end(source, at),
                b'\'' | b'"' => at = code::quoted_end(source, at),
                b' ' | b'\t' | b')' | b'}' | b']' | b',' => break,
                _ => at += 1,
            }
        }
        at
    }
}
