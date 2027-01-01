//! Only a comma at the object's own depth separates members. Calls, arrays
//! and computed keys can all contain commas and further object literals.

use super::{Lexeme, Sink, comment};

const MAX_OBJECTS: usize = 64;

#[derive(Default)]
struct Object {
    depth: usize,
    member: bool,
    computed: bool,
}

#[derive(Default)]
pub(super) struct Objects {
    current: Object,
    outer: Vec<Object>,
}

impl Objects {
    pub(super) fn open<P, S: Sink<P>>(
        &mut self,
        depth: usize,
        start: usize,
        sink: &mut S,
        role: &impl Fn(Lexeme) -> P,
    ) {
        // Bound the number of scopes attached to one token on deep input.
        if self.outer.len() + 1 >= MAX_OBJECTS {
            return;
        }
        if self.current.depth != 0 {
            self.outer.push(std::mem::take(&mut self.current));
        }
        self.current.depth = depth;
        if S::SCOPES {
            sink.open(role(Lexeme::ObjectLiteral), start);
        }
    }

    #[inline]
    pub(super) fn member<P, S: Sink<P>>(
        &mut self,
        depth: usize,
        bytes: &[u8],
        start: usize,
        sink: &mut S,
        role: &impl Fn(Lexeme) -> P,
    ) -> bool {
        if depth == 0 || depth != self.current.depth {
            return false;
        }
        match bytes[start] {
            b',' | b'}' | b')' | b']' => {
                if S::SCOPES && self.current.member {
                    sink.close(start);
                }
                self.current.member = false;
                return false;
            }
            b'/' if matches!(bytes.get(start + 1), Some(b'/' | b'*')) => return false,
            _ if self.current.member => return false,
            _ => {}
        }
        self.current.member = true;
        if S::SCOPES {
            sink.open(role(Lexeme::ObjectMember), start);
            if bytes[start] == b'[' {
                self.current.computed = true;
                sink.open(role(Lexeme::ObjectKey), start);
                sink.open(role(Lexeme::ComputedKey), start);
            }
        }
        true
    }

    pub(super) fn closer<P, S: Sink<P>>(
        &mut self,
        depth: usize,
        bytes: &[u8],
        end: usize,
        sink: &mut S,
    ) {
        if depth < self.current.depth {
            if S::SCOPES {
                sink.close(end);
            }
            self.current = self.outer.pop().unwrap_or_default();
        } else if S::SCOPES && depth == self.current.depth && self.current.computed {
            sink.close(end);
            sink.close(key_end(bytes, end).unwrap_or(end));
            self.current.computed = false;
        }
    }

    pub(super) fn finish<P, S: Sink<P>>(mut self, end: usize, sink: &mut S) {
        while S::SCOPES && self.current.depth != 0 {
            if self.current.computed {
                sink.close(end);
                sink.close(end);
            }
            if self.current.member {
                sink.close(end);
            }
            sink.close(end);
            self.current = self.outer.pop().unwrap_or_default();
        }
    }
}

// The scope includes the separator, but the property capture stops before it.
// A shorthand property has no separator and keeps its variable role.
pub(super) fn key<P, S: Sink<P>>(
    bytes: &[u8],
    start: usize,
    end: usize,
    sink: &mut S,
    role: &impl Fn(Lexeme) -> P,
) -> bool {
    let Some(stop) = key_end(bytes, end) else {
        return false;
    };
    let end = if S::SCOPES { stop } else { end };
    sink.token(role(Lexeme::ObjectKey), start..end);
    true
}

fn key_end(bytes: &[u8], mut at: usize) -> Option<usize> {
    while let Some(&ch) = bytes.get(at) {
        match ch {
            b':' => return Some(at + 1),
            b'/' => at = comment(bytes, at)?,
            _ if ch.is_ascii_whitespace() => at += 1,
            _ => break,
        }
    }
    None
}
