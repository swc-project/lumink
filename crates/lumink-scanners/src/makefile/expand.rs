//! Find Make references before classifying rule punctuation. A colon inside
//! $(src:%.c=%.o) or a semicolon inside $(shell ...) belongs to the expansion.

use memchr::{memchr2_iter, memchr3};
use swc_next_simd::memchr::AsciiByteSet;

use super::{MAX_DEPTH, Part, Scanner, Sink, ascii};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Context {
    Plain,
    Target,
    Prerequisites,
    Condition,
    Function,
    Pattern,
}

pub(super) fn reference_end(text: &str, at: usize) -> usize {
    let b = text.as_bytes();
    match b.get(at + 1) {
        Some(b'(' | b'{') => {
            let open = b[at + 1];
            let close = if open == b'(' { b')' } else { b'}' };
            let mut nested = 0usize;
            for off in memchr2_iter(open, close, &b[at + 2..]) {
                let p = at + 2 + off;
                if b[p] == open {
                    nested += 1;
                } else if nested == 0 {
                    return p + 1;
                } else {
                    nested -= 1;
                }
            }
            b.len()
        }
        _ => ascii::next_char(text, at + 1),
    }
}

fn builtin(name: &str) -> bool {
    matches!(
        name,
        "MAKEFILES"
            | "VPATH"
            | "SHELL"
            | "MAKESHELL"
            | "MAKE"
            | "MAKELEVEL"
            | "MAKEFLAGS"
            | "MAKECMDGOALS"
            | "CURDIR"
            | "SUFFIXES"
            | ".LIBPATTERNS"
    )
}

fn function(name: &str) -> bool {
    matches!(
        name,
        "subst"
            | "patsubst"
            | "strip"
            | "findstring"
            | "filter"
            | "filter-out"
            | "sort"
            | "word"
            | "words"
            | "wordlist"
            | "firstword"
            | "lastword"
            | "dir"
            | "notdir"
            | "suffix"
            | "basename"
            | "addsuffix"
            | "addprefix"
            | "join"
            | "wildcard"
            | "realpath"
            | "abspath"
            | "info"
            | "error"
            | "warning"
            | "shell"
            | "foreach"
            | "if"
            | "or"
            | "and"
            | "intcmp"
            | "let"
            | "call"
            | "eval"
            | "value"
            | "file"
            | "guile"
            | "origin"
            | "flavor"
    )
}

fn automatic(byte: u8) -> bool {
    matches!(byte, b'@' | b'%' | b'<' | b'?' | b'^' | b'+' | b'|' | b'*')
}

impl<'s, S: Sink<Part<'s>>> Scanner<'s, '_, S> {
    pub(super) fn expand(&mut self, mut at: usize, end: usize, context: Context, depth: usize) {
        if depth >= MAX_DEPTH {
            return;
        }
        const SPECIAL: AsciiByteSet = AsciiByteSet::new(b"$\\%*,()\"'");
        let text = &self.source[..end];
        let b = text.as_bytes();
        while let Some(off) = SPECIAL.find(&b[at..]) {
            at += off;
            let part = match b[at] {
                b'$' => {
                    let next = reference_end(text, at);
                    self.reference(at, next, depth + 1);
                    at = next;
                    continue;
                }
                b'\\' if matches!(self.source.as_bytes().get(at + 1), Some(b'\r' | b'\n')) => {
                    Part::Continuation
                }
                b'\\' if matches!(b.get(at + 1), Some(b'\\' | b'%' | b':' | b'|' | b'*')) => {
                    at += 2;
                    continue;
                }
                b'%' if matches!(
                    context,
                    Context::Target | Context::Prerequisites | Context::Pattern | Context::Function
                ) =>
                {
                    Part::Placeholder
                }
                b'*' if matches!(context, Context::Prerequisites | Context::Function) => {
                    Part::Placeholder
                }
                b',' if context == Context::Condition => Part::Comma,
                b'(' | b')' if context == Context::Condition => Part::Bracket,
                b'\'' | b'"' if context == Context::Condition => {
                    at = self.condition_string(text, at, depth);
                    continue;
                }
                _ => {
                    at += 1;
                    continue;
                }
            };
            self.sink.token(part, at..at + 1);
            at += 1;
        }
    }

    fn condition_string(&mut self, text: &str, at: usize, depth: usize) -> usize {
        let b = text.as_bytes();
        let mut end = at + 1;
        while end < b.len() && b[end] != b[at] {
            end = if b[end] == b'$' {
                reference_end(text, end)
            } else {
                end + 1
            };
        }
        let next = end + usize::from(end < b.len());
        self.sink.token(Part::Text, at..next);
        self.sink.token(Part::Separator, at..at + 1);
        self.expand(at + 1, end, Context::Plain, depth);
        self.sink.token(Part::Separator, end..next);
        next
    }

    pub(super) fn reference(&mut self, start: usize, end: usize, depth: usize) {
        let b = self.source.as_bytes();
        let name = start + 1;
        if name == end || !matches!(b[name], b'(' | b'{') {
            if S::SCOPES {
                self.sink.token(Part::Short, start..end);
                return;
            }
            if &self.source[start..end] == "$$" {
                // In a command the shell projection already marks a
                // dollar introducing an expansion. Keep the Make scope.
                if self.shell_depth == 0 {
                    self.sink.token(Part::Dollar, start..end);
                }
                return;
            }
            self.sink.token(Part::Dollar, start..name);
            if name < end {
                let role = if automatic(b[name]) {
                    Part::Automatic
                } else {
                    Part::Name(&self.source[name..end])
                };
                self.sink.token(role, name..end);
            }
            return;
        }

        let close = if b[name] == b'(' { b')' } else { b'}' };
        let value_end = end - usize::from(b[end - 1] == close);
        if S::SCOPES {
            self.sink.token(Part::Reference, start..end);
            self.sink.token(Part::Marker, start..name + 1);
        } else {
            self.sink.token(Part::Dollar, start..name);
            self.sink.token(Part::Bracket, name..name + 1);
        }
        self.reference_body(name + 1, value_end, depth);
        if value_end < end {
            self.sink.token(
                if S::SCOPES {
                    Part::Marker
                } else {
                    Part::Bracket
                },
                value_end..end,
            );
        }
    }

    fn reference_body(&mut self, start: usize, end: usize, depth: usize) {
        let b = self.source.as_bytes();
        let body = &self.source[start..end];
        let len = body
            .bytes()
            .take_while(|b| b.is_ascii_lowercase() || *b == b'-')
            .count();
        let name = &body[..len];
        if len < body.len() && b[start + len].is_ascii_whitespace() && function(name) {
            self.sink.token(Part::Call, start..end);
            let after = start + len;
            self.sink.token(Part::Function(name), start..after);
            let args = after + ascii::skip_spaces(&b[after..end]);
            // A recipe may invoke a shell function. Each shell scan has its
            // own nesting limit, so bound cross-language re-entry separately.
            if name == "shell" && self.shell_depth < 2 && depth < MAX_DEPTH {
                self.command(args, end, depth);
            } else if matches!(name, "origin" | "flavor") {
                self.sink.token(Part::Variable, args..end);
                self.expand(args, end, Context::Plain, depth);
            } else {
                self.arguments(name, args, end, b[start - 1], depth);
            }
            return;
        }
        if S::SCOPES {
            let part = if builtin(body) {
                Part::BuiltinVariable
            } else {
                Part::Variable
            };
            self.sink.token(part, start..end);
            if !body.contains('$') {
                return;
            }
        } else if matches!(body.as_bytes(), [c] | [c, b'D' | b'F'] if automatic(*c)) {
            for i in start..end {
                self.sink.token(Part::Automatic, i..i + 1);
            }
            return;
        }
        // The TextMate variable scope includes the substitution suffix.
        // Keep the Make name and suffix delimiters separate for Zed.
        let mut at = start;
        let mut word = start;
        let mut substitution = false;
        while let Some(off) = memchr3(b'$', b':', b'=', &b[at..end]) {
            at += off;
            if !substitution && word < at {
                self.sink
                    .token(Part::Name(&self.source[word..at]), word..at);
            }
            if b[at] == b'$' {
                let next = reference_end(&self.source[..end], at);
                if depth < MAX_DEPTH {
                    self.reference(at, next, depth + 1);
                }
                at = next;
            } else {
                substitution = true;
                let part = if b[at] == b':' {
                    Part::Separator
                } else {
                    Part::Substitution
                };
                self.sink.token(part, at..at + 1);
                at += 1;
            }
            word = at;
        }
        if !substitution && word < end {
            self.sink
                .token(Part::Name(&self.source[word..end]), word..end);
        }
    }

    fn arguments(&mut self, name: &'s str, start: usize, end: usize, open: u8, depth: usize) {
        // Commas inside nested references or balanced literal delimiters
        // must not split the outer function's arguments.
        let text = &self.source[..end];
        let b = text.as_bytes();
        let close = if open == b'(' { b')' } else { b'}' };
        let mut begin = start;
        let mut at = start;
        let mut nested = 0usize;
        while at < end {
            match b[at] {
                b'$' => {
                    at = reference_end(text, at);
                    continue;
                }
                c if c == open => nested += 1,
                c if c == close => nested = nested.saturating_sub(1),
                b',' if nested == 0 => {
                    self.argument(name, begin, at, depth);
                    self.sink.token(Part::Comma, at..at + 1);
                    begin = at + 1;
                }
                _ => (),
            }
            at += 1;
        }
        self.argument(name, begin, end, depth);
    }

    fn argument(&mut self, name: &'s str, start: usize, end: usize, depth: usize) {
        self.sink.token(Part::Text, start..end);
        if matches!(name, "error" | "warning" | "info") {
            self.sink.token(Part::Diagnostic(name), start..end);
        }
        self.expand(start, end, Context::Function, depth);
    }
}
