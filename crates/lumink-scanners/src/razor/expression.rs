//! Find the extent of a Razor transition without asking C# to parse a
//! partial document or consuming the following HTML as part of an expression.

use memchr::{memchr, memmem};

use super::{Block, MAX_DEPTH, Markup, Part, Scanner, Sink};
use crate::{ascii, code};

impl<'src, S: Sink<Part<'src>>> Scanner<'src, '_, S> {
    pub(super) fn transition(&mut self, start: usize, attribute: bool, depth: usize) -> usize {
        let at = start + 1;
        match self.bytes.get(at) {
            Some(b'*') => return self.comment(start),
            Some(b'@') => {
                self.sink.token(Part::Escape, start..at + 1);
                return at + 1;
            }
            Some(b'(') => {
                self.sink.open(Part::Explicit, start);
                self.sink.token(Part::ExpressionMark, start..at);
                let end = self.condition(at, true);
                self.sink.close(end);
                return end;
            }
            Some(b'{') if !attribute && depth < MAX_DEPTH => {
                return self.block(at, Block::Code, depth + 1);
            }
            _ => {}
        }
        // A literal email address in text or an attribute is not an expression.
        if !self.identifier(at)
            || self.source[..start]
                .chars()
                .next_back()
                .is_some_and(unicode_ident::is_xid_continue)
        {
            return at;
        }
        let end = code::ident_end(self.source, at, b"");
        let name = &self.source[at..end];
        if !attribute
            && depth < MAX_DEPTH
            && let Some(next) = self.directive(start, end, name, depth + 1)
        {
            return next;
        }
        let (first, name_end) =
            if name == "await" && self.bytes.get(end).is_some_and(u8::is_ascii_whitespace) {
                let first = end + ascii::skip_spaces(&self.bytes[end..]);
                (first, code::ident_end(self.source, first, b""))
            } else {
                (at, end)
            };
        let end = self.implicit_end(name_end);
        self.sink.token(Part::Implicit, start..end);
        self.sink.token(Part::ExpressionMark, start..at);
        if first != at {
            self.sink.token(Part::Coroutine, start..at);
        }
        self.sink.token(Part::Code, at..end);
        if first != at {
            self.await_prefix(at, first);
        }
        self.code(first..end);
        if S::SCOPES {
            self.arguments.clear();
        }
        end
    }

    pub(super) fn await_prefix(&mut self, start: usize, next: usize) {
        let end = start + "await".len();
        self.sink.token(Part::AwaitPrefix, start..next);
        self.sink.token(Part::Await, start..end);
        self.sink.token(Part::Coroutine, start..end);
    }

    fn identifier(&self, at: usize) -> bool {
        match self.bytes.get(at) {
            Some(c) if c.is_ascii() => c.is_ascii_alphabetic() || *c == b'_',
            Some(_) => self.source[at..]
                .chars()
                .next()
                .is_some_and(unicode_ident::is_xid_start),
            None => false,
        }
    }

    fn implicit_end(&mut self, mut at: usize) -> usize {
        loop {
            let access = if matches!(self.bytes.get(at), Some(b'?' | b'!')) {
                at + 1
            } else {
                at
            };
            match self.bytes.get(access) {
                Some(b'.') if self.identifier(access + 1) => {
                    at = code::ident_end(self.source, access + 1, b"");
                }
                Some(b'(') if self.bytes[at] == b'?' => return at,
                Some(b'[' | b'(') => {
                    let end = self.balanced(access, 0);
                    at = end + usize::from(end < self.bytes.len());
                    if S::SCOPES {
                        self.arguments.push_back(access..at);
                    }
                }
                _ => return at,
            }
        }
    }

    fn comment(&mut self, start: usize) -> usize {
        let body = start + 2;
        let close = memmem::find(&self.bytes[body..], b"*@").map(|n| body + n);
        let end = close.map_or(self.bytes.len(), |at| at + 2);
        self.sink.token(Part::Comment, start..end);
        self.sink.token(Part::CommentMark, start..body - 1);
        self.sink.token(Part::CommentStar, body - 1..body);
        self.sink
            .token(Part::CommentText, body..close.unwrap_or(end));
        if let Some(at) = close {
            self.sink.token(Part::CommentStar, at..at + 1);
            self.sink.token(Part::CommentMark, at + 1..end);
        }
        end
    }

    pub(super) fn condition(&mut self, open: usize, explicit: bool) -> usize {
        let close = self.balanced(open, 0);
        self.sink.token(Part::ParenOpen(explicit), open..open + 1);
        self.code(open + 1..close);
        if close < self.bytes.len() {
            self.sink
                .token(Part::ParenClose(explicit), close..close + 1);
            close + 1
        } else {
            close
        }
    }

    pub(super) fn block(&mut self, open: usize, kind: Block, depth: usize) -> usize {
        if kind == Block::Code {
            self.sink.open(Part::Block(kind), open - 1);
            self.sink.token(Part::BlockMark, open - 1..open);
        } else {
            self.sink.open(Part::Block(kind), open);
        }
        self.sink.token(Part::Open(kind), open..open + 1);
        let source_scope = matches!(kind, Block::Code | Block::Directive);
        if source_scope {
            self.sink.open(Part::Code, open + 1);
        }
        let close = if kind == Block::Section {
            self.markup(open + 1, Markup::Section, depth)
        } else {
            self.body(open + 1, depth, kind == Block::Directive)
        };
        if source_scope {
            self.sink.close(close);
        }
        let end = if close < self.bytes.len() {
            self.sink.token(Part::Close(kind), close..close + 1);
            close + 1
        } else {
            close
        };
        self.sink.close(end);
        end
    }

    // Emit maximal C# slices between markup islands. '<' inside a generic
    // type or comparison must not switch to HTML mode.
    fn body(&mut self, mut start: usize, depth: usize, members: bool) -> usize {
        let mut at = start;
        let mut braces = 0usize;
        let mut markup = true;
        while let Some(&c) = self.bytes.get(at) {
            match c {
                b'}' if braces == 0 => break,
                b'}' => braces -= 1,
                b'{' => braces += 1,
                b'<' if markup && self.is_tag(at) => {
                    self.fragment(start..at, members && braces == 0);
                    at = self.markup(at, Markup::Element, depth);
                    start = at;
                    continue;
                }
                b'@' if self.bytes.get(at + 1) == Some(&b'<') && self.is_tag(at + 1) => {
                    self.fragment(start..at, members && braces == 0);
                    self.sink.token(Part::ExpressionMark, at..at + 1);
                    at = self.markup(at + 1, Markup::Element, depth);
                    start = at;
                    continue;
                }
                b'@' if matches!(self.bytes.get(at + 1), Some(b'*' | b':')) => {
                    self.fragment(start..at, members && braces == 0);
                    if self.bytes[at + 1] == b'*' {
                        at = self.comment(at);
                    } else {
                        self.sink.token(Part::Line, at..at + 2);
                        at = self.markup(at + 2, Markup::Line, depth);
                    }
                    start = at;
                    continue;
                }
                b'@' if markup && depth < MAX_DEPTH => {
                    if let Some((word, name)) = self.statement_head(at + 1, self.word(at + 1)) {
                        self.fragment(start..at, members && braces == 0);
                        at = self.statement(at, word, name, depth + 1);
                        start = at;
                        continue;
                    }
                }
                b'"' | b'\'' | b'/' => {
                    if let Some(end) = self.skip_literal(at, 0) {
                        if c != b'/' {
                            markup = false;
                        }
                        at = end;
                        continue;
                    }
                }
                b' ' | b'\t' => {
                    at += 1;
                    continue;
                }
                _ => {}
            }
            markup = matches!(c, b'{' | b'}' | b';' | b':' | b'\n' | b'\r');
            at += 1;
        }
        self.fragment(start..at, members && braces == 0);
        at
    }

    // Return the closing delimiter itself, or EOF for incomplete input.
    fn balanced(&self, open: usize, depth: usize) -> usize {
        let left = self.bytes[open];
        let right = match left {
            b'(' => b')',
            b'[' => b']',
            _ => b'}',
        };
        let mut count = 1;
        let mut at = open + 1;
        while let Some(&c) = self.bytes.get(at) {
            if c == left {
                count += 1;
            } else if c == right {
                count -= 1;
                if count == 0 {
                    break;
                }
            } else if matches!(c, b'"' | b'\'' | b'/')
                && let Some(end) = self.skip_literal(at, depth)
            {
                at = end;
                continue;
            }
            at += 1;
        }
        at
    }

    fn skip_literal(&self, at: usize, depth: usize) -> Option<usize> {
        let bytes = self.bytes;
        match bytes[at] {
            b'/' => match bytes.get(at + 1) {
                Some(b'/') => Some(at + ascii::line_end(&bytes[at..])),
                Some(b'*') => Some(code::block_comment_end(bytes, at, false)),
                _ => None,
            },
            b'"' if bytes[at..].starts_with(b"\"\"\"") => {
                let width = bytes[at..].iter().take_while(|&&c| c == b'"').count();
                let start = at + width;
                let close = memmem::find(&bytes[start..], &bytes[at..start]);
                Some(close.map_or(bytes.len(), |n| start + n + width))
            }
            b'"' => {
                let prefix = &bytes[..at];
                let verbatim = prefix.ends_with(b"@") || prefix.ends_with(b"@$");
                let interpolated = prefix.ends_with(b"$") || prefix.ends_with(b"$@");
                if interpolated && depth < MAX_DEPTH {
                    return Some(self.interpolation_end(at + 1, verbatim, depth + 1));
                }
                if !verbatim {
                    return Some(code::quoted_end(self.source, at));
                }
                let mut i = at + 1;
                while let Some(n) = memchr(b'"', &bytes[i..]) {
                    i += n + 1;
                    if bytes.get(i) != Some(&b'"') {
                        return Some(i);
                    }
                    i += 1;
                }
                Some(bytes.len())
            }
            _ => Some(code::quoted_end(self.source, at)),
        }
    }

    fn interpolation_end(&self, mut at: usize, verbatim: bool, depth: usize) -> usize {
        while let Some(&c) = self.bytes.get(at) {
            match c {
                b'"' if verbatim && self.bytes.get(at + 1) == Some(&b'"') => at += 2,
                b'"' => return at + 1,
                b'\\' if !verbatim => at = ascii::next_char(self.source, at + 1),
                b'\r' | b'\n' if !verbatim => break,
                b'{' if self.bytes.get(at + 1) == Some(&b'{') => at += 2,
                b'{' => {
                    let end = self.balanced(at, depth);
                    if end == self.bytes.len() {
                        return end;
                    }
                    at = end + 1;
                }
                _ => at += 1,
            }
        }
        at
    }
}
