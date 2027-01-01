//! Context for a flat signature. Probe the declaration name once and keep
//! the opening delimiter offset so both projections see the same name roles.

use super::{Lexeme, Lexeme::*};
use crate::{ascii, code};

#[derive(Default)]
pub(super) struct Signature {
    open: usize,
    depth: usize,
    parameters: bool,
    types_end: usize,
}

impl Signature {
    pub(super) fn declaration(&mut self, src: &str, end: usize, keyword: Lexeme) -> Lexeme {
        let b = src.as_bytes();
        let name = end + ascii::skip_spaces(&b[end..]);
        let stop = code::ident_end(src, name, b"$");
        let open = stop + ascii::skip_spaces(&b[stop..]);
        let kind = match (keyword, b.get(open)) {
            (Interface, Some(b'{')) if stop > name => InterfaceHead,
            (Function, Some(b'(')) if stop > name => FunctionHead,
            (Function, Some(b'(')) => AnonymousFunction,
            _ => return keyword,
        };
        self.open = open;
        kind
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
