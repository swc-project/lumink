//! Reuse the names probed for declarations. Consume simple bindings and
//! parameter prefixes, leaving complex expressions to the main scanner.

use super::{Conditionals, Lexeme, Lexeme::*, Position, Syntax, Token, name};
use crate::{ascii, code};
use std::ops::Range;

#[derive(Default)]
pub(super) struct Signature {
    open: usize,
    depth: usize,
    parameters: bool,
    types_end: usize,
}

impl Signature {
    // Keep one copy of the header scanner across hosts and projections.
    pub(super) fn declaration(
        &mut self,
        src: &str,
        range: Range<usize>,
        token: Token,
        conditionals: &mut Conditionals,
        track_roles: bool,
        emit: &mut dyn FnMut(Lexeme, Range<usize>),
    ) -> Option<(usize, Position)> {
        let Token(syntax, keyword) = token;
        let bytes = src.as_bytes();
        let start = range.end + ascii::skip_spaces(&bytes[range.end..]);
        if matches!(keyword, Storage) {
            // A pending declaration name or type argument can override the word's role.
            if range.start < self.open || range.start < self.types_end {
                return None;
            }
            let (end, next, sep @ (b'=' | b':')) = word_boundary(src, start)? else {
                return None;
            };
            if sep == b'=' && matches!(bytes.get(next + 1), Some(b'=' | b'>')) {
                return None;
            }
            let kind = name(
                &bytes[start..end],
                sep,
                false,
                matches!(syntax, Syntax::Ts | Syntax::Tsx),
            );
            if !matches!(kind, Name | ClassName | TypeName) {
                return None;
            }
            emit(Storage, range);
            emit(
                self.name(kind, start, next, sep, conditionals.depth),
                start..end,
            );
            let mark = if sep == b'=' {
                Assign
            } else {
                conditionals.punctuation(sep, Colon)
            };
            emit(mark, next..next + 1);
            return Some((next + 1, Position::Operand));
        }
        let end = code::ident_end(src, start, b"$");
        let open = end + ascii::skip_spaces(&bytes[end..]);
        let head = match (keyword, bytes.get(open)) {
            (Interface, Some(b'{')) if end > start => InterfaceHead,
            (Function, Some(b'(')) if end > start => FunctionHead,
            (Function, Some(b'(')) => AnonymousFunction,
            _ => return None,
        };
        if track_roles {
            self.open = open;
        }
        emit(head, range);
        if start != end {
            // A digit can begin a numeric token and another declaration keyword
            // can replace the pending head during error recovery.
            if bytes[start].is_ascii_digit()
                || matches!(&bytes[start..end], b"function" | b"interface")
            {
                return Some((start, Position::Value));
            }
            let kind = if !track_roles {
                name(&bytes[start..end], b'(', false, false)
            } else if matches!(head, InterfaceHead) {
                InterfaceName
            } else {
                FunctionName
            };
            emit(kind, start..end);
        }
        if matches!(head, InterfaceHead) {
            return Some((open, Position::Value));
        }
        conditionals.punctuation(b'(', Round);
        self.mark(open, b'(', Round, conditionals.depth);
        emit(Round, open..open + 1);
        let at = self.parameter_prefix(src, open + 1, syntax, emit);
        if bytes.get(at) != Some(&b')') {
            return Some((at, Position::Operand));
        }
        conditionals.punctuation(b')', Round);
        self.mark(at, b')', Round, conditionals.depth);
        emit(Round, at..at + 1);
        Some((at + 1, Position::Value))
    }

    // Consume complete identifier/separator pairs only. A default value,
    // comment or nested type resumes the expression scanner at the first
    // unconsumed token with the same parameter group still open.
    fn parameter_prefix(
        &self,
        src: &str,
        mut at: usize,
        syntax: Syntax,
        emit: &mut dyn FnMut(Lexeme, Range<usize>),
    ) -> usize {
        let bytes = src.as_bytes();
        let typed = matches!(syntax, Syntax::Ts | Syntax::Tsx);
        loop {
            at += ascii::skip_spaces(&bytes[at..]);
            let Some((end, next, sep @ (b',' | b')' | b':'))) = word_boundary(src, at) else {
                return at;
            };
            let kind = name(&bytes[at..end], sep, false, typed);
            if matches!(kind, Function | Interface) {
                return at;
            }
            emit(self.name(kind, at, next, sep, self.depth), at..end);
            if sep == b')' {
                return next;
            }
            emit(if sep == b',' { Comma } else { Colon }, next..next + 1);
            at = next + 1;
        }
    }

    pub(super) fn generic(&mut self, src: &str, at: usize, kind: Lexeme) -> Lexeme {
        if let Some(end) = type_arguments(src, at) {
            self.types_end = end;
            return GenericCall;
        }
        kind
    }

    #[inline]
    pub(super) fn name(
        &self,
        kind: Lexeme,
        start: usize,
        next: usize,
        after: u8,
        depth: usize,
    ) -> Lexeme {
        if next == self.open {
            return if after == b'(' {
                FunctionName
            } else {
                InterfaceName
            };
        }
        if matches!(after, b':' | b'?')
            && self.in_list(depth)
            && matches!(kind, Name | ClassName | Object | TypeName)
        {
            return if self.parameters { Parameter } else { Field };
        }
        if start < self.types_end && !matches!(kind, TypeName) {
            return TypeArgument;
        }
        kind
    }

    pub(super) fn in_list(&self, depth: usize) -> bool {
        self.depth != 0 && self.depth == depth
    }

    #[inline]
    pub(super) fn mark(&mut self, at: usize, ch: u8, kind: Lexeme, depth: usize) -> Lexeme {
        match ch {
            b'(' | b'{' if (at == self.open && at != 0) || (ch == b'{' && at < self.types_end) => {
                self.depth = depth;
                self.parameters = ch == b'(';
            }
            b')' | b'}' | b']' if self.depth > depth => self.depth = 0,
            b'<' if at < self.types_end => return TypeOpen,
            b'>' if at == self.types_end && at != 0 => return TypeClose,
            _ => {}
        }
        kind
    }
}

fn word_boundary(src: &str, start: usize) -> Option<(usize, usize, u8)> {
    let bytes = src.as_bytes();
    if !matches!(
        bytes.get(start),
        Some(b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'$' | 128..)
    ) {
        return None;
    }
    let end = code::ident_end(src, start, b"$");
    let next = end + ascii::skip_spaces(&bytes[end..]);
    Some((end, next, *bytes.get(next)?))
}

// Stop at nested angles and braces. Failed probes cannot rescan a nested
// call or consume comparisons as type arguments.
fn type_arguments(src: &str, start: usize) -> Option<usize> {
    let b = src.as_bytes();
    let mut at = start + 1;
    loop {
        at += ascii::skip_spaces(&b[at..]);
        if b.get(at) == Some(&b'{') {
            at += 1;
            while let Some(&ch) = b.get(at) {
                if ch == b'}' {
                    break;
                }
                if !ch.is_ascii_alphanumeric()
                    && !ch.is_ascii_whitespace()
                    && !matches!(
                        ch,
                        b'_' | b'$' | b':' | b'?' | b',' | b';' | b'[' | b']' | b'|' | 128..
                    )
                {
                    return None;
                }
                at += 1;
            }
            b.get(at)?;
            at += 1;
        } else {
            let end = code::ident_end(src, at, b"$");
            if end == at {
                return None;
            }
            at = end;
        }
        at += ascii::skip_spaces(&b[at..]);
        match b.get(at)? {
            b',' => at += 1,
            b'>' => {
                let tail = &b[at + 1..];
                return (tail.get(ascii::skip_spaces(tail)) == Some(&b'(')).then_some(at);
            }
            _ => return None,
        }
    }
}
