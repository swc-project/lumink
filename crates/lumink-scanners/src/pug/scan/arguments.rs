//! JavaScript can contain the same punctuation as a Pug argument list.
//! Only separators outside a quoted or balanced expression belong to Pug.

use super::{Part, Scanner};
use crate::{ascii, code, markup, projection::Sink};

#[derive(Clone, Copy)]
pub(super) enum Stop {
    Case,
    Attribute,
    Argument,
    Inline,
}

fn continuation(byte: u8) -> bool {
    matches!(
        byte,
        b'.' | b':'
            | b'?'
            | b'='
            | b'+'
            | b'-'
            | b'*'
            | b'/'
            | b'%'
            | b'&'
            | b'|'
            | b'<'
            | b'>'
            | b'^'
            | b'~'
            | b'!'
    )
}

impl<'s, S: Sink<Part<'s>>> Scanner<'s, '_, S> {
    pub(super) fn js_end(&self, start: usize, limit: usize, stop: Stop) -> usize {
        let source = &self.source[..limit];
        let bytes = source.as_bytes();
        let mut at = start;
        let mut ternary = 0usize;
        while at < limit {
            match bytes[at] {
                b'?' if matches!(stop, Stop::Case) => {
                    if matches!(bytes.get(at + 1), Some(b'.' | b'?')) {
                        at += 2;
                    } else {
                        ternary += 1;
                        at += 1;
                    }
                }
                b':' if matches!(stop, Stop::Case) => {
                    if ternary == 0 {
                        break;
                    }
                    ternary -= 1;
                    at += 1;
                }
                b']' if matches!(stop, Stop::Inline) => break,
                b',' if matches!(stop, Stop::Attribute | Stop::Argument) => break,
                b'\'' | b'"' | b'`' => at = markup::quoted_end(source, at),
                b'(' | b'[' | b'{' => at = markup::balanced_end(source, at),
                b'/' if bytes[at..].starts_with(b"/*") => {
                    at = code::block_comment_end(bytes, at, false)
                }
                b'/' if bytes[at..].starts_with(b"//") => at += ascii::line_end(&bytes[at..]),
                b if matches!(stop, Stop::Attribute) && b.is_ascii_whitespace() => {
                    let mut next = at + 1;
                    while next < limit && bytes[next].is_ascii_whitespace() {
                        next += 1;
                    }
                    if at > start
                        && !continuation(bytes[at - 1])
                        && (next == limit || !continuation(bytes[next]))
                    {
                        break;
                    }
                    at = next;
                }
                _ => at += 1,
            }
        }
        at
    }

    // Return body and full end separately. When truncated, no final byte
    // belongs to a delimiter, even if the last character is non-ASCII.
    fn arguments(&self, at: usize, limit: usize) -> (usize, usize) {
        let after = markup::balanced_end(&self.source[..limit], at);
        let end = after - usize::from(self.bytes[after - 1] == b')');
        (end, after)
    }

    pub(super) fn attributes(&mut self, open: usize, limit: usize) -> usize {
        let (end, after) = self.arguments(open, limit);
        self.out.token(Part::Attributes, open..after);
        self.out.token(Part::Paren, open..open + 1);
        let mut at = open + 1;
        while at < end {
            let byte = self.bytes[at];
            if byte.is_ascii_whitespace() || byte == b',' {
                at += 1;
                continue;
            }
            let start = at;
            let binding = matches!(byte, b'*' | b'(' | b'[');
            match byte {
                b'(' | b'[' => at = markup::balanced_end(&self.source[..end], at),
                b'\'' | b'"' => at = code::quoted_end(&self.source[..end], at),
                _ => {
                    while at < end
                        && !matches!(
                            self.bytes[at],
                            b',' | b'=' | b'!' | b' ' | b'\t' | b'\n' | b'\r'
                        )
                    {
                        at += 1;
                    }
                }
            }
            if at > start {
                self.out.token(Part::Attribute, start..at);
                let symbol_end = if binding {
                    at
                } else {
                    memchr::memchr(b'.', &self.bytes[start..at]).map_or(at, |n| start + n)
                };
                self.out.token(Part::Symbol, start..symbol_end);
                if binding {
                    self.out.token(Part::Keyword, start..at);
                    if byte == b'(' && at > start + 2 && self.bytes[at - 1] == b')' {
                        self.out.token(Part::Attribute, start + 1..at - 1);
                    }
                }
            }
            at = self.spaces(at).min(end);
            if at < end && self.bytes[at] == b'!' {
                at += 1;
            }
            if at < end && self.bytes[at] == b'=' {
                let value = self.spaces(at + 1).min(end);
                let stop = self.js_end(value, end, Stop::Attribute);
                self.out.token(Part::Value, at..stop);
                self.js(value..stop);
                at = stop;
            }
            debug_assert!(at > start);
        }
        self.out.token(Part::Paren, end..after);
        after
    }

    pub(super) fn spread(&mut self, at: usize, limit: usize) -> usize {
        let open = at + "&attributes".len();
        let (end, after) = self.arguments(open, limit);
        self.out.token(Part::Spread, at..after);
        self.out.token(Part::SpreadMark, at..open + 1);
        if &self.source[open + 1..end] == "attributes" {
            self.out.token(Part::SpreadName, open + 1..end);
        } else {
            self.js(open + 1..end);
        }
        self.out.token(Part::SpreadMark, end..after);
        after
    }

    // A default or named argument is a property of the mixin, whereas
    // an arrow parameter or equality test stays inside JavaScript.
    fn mixin_args(&mut self, mut start: usize, end: usize) {
        while start < end {
            let stop = self.js_end(start, end, Stop::Argument);
            let at = self.spaces(start).min(stop);
            let name_end = code::ident_end(&self.source[..stop], at, b"$-");
            let op = self.spaces(name_end).min(stop);
            if name_end > at
                && op < stop
                && self.bytes[op] == b'='
                && !matches!(self.bytes.get(op + 1), Some(b'=' | b'>'))
            {
                self.out.token(Part::NamedArgument, at..name_end);
                start = op + 1;
            }
            let after = stop + usize::from(stop < end);
            self.js(start..after);
            start = after;
        }
    }

    pub(super) fn mixin(&mut self, start: usize, limit: usize, definition: bool) -> usize {
        let at = if definition {
            self.spaces(start + "mixin".len())
        } else {
            start + 1
        };
        self.out.token(Part::FunctionMarker, start..at);
        if definition {
            self.keyword(start..start + "mixin".len());
        } else {
            self.out.token(Part::Delimiter, start..at);
        }
        let name_end = if self.bytes[at..limit].starts_with(b"#{") {
            self.interpolation(at, limit, false)
        } else {
            let name_end = code::ident_end(&self.source[..limit], at, b"-");
            self.out.token(Part::MixinName { definition }, at..name_end);
            name_end
        };
        if name_end == limit || self.bytes[name_end] != b'(' {
            return name_end;
        }
        let (end, after) = self.arguments(name_end, limit);
        let params = name_end + 1..end;
        let args = &self.source[params.clone()];
        if definition
            && !args.trim().is_empty()
            && args.split(',').all(|arg| {
                let s = arg.trim();
                !s.is_empty() && code::ident_end(s, 0, b"$") == s.len()
            })
        {
            self.out.token(Part::ParamBegin, name_end..name_end + 1);
            self.out.token(Part::Parameters, params.clone());
            let mut at = params.start;
            for arg in args.split(',') {
                let name = at + arg.len() - arg.trim_start().len();
                self.out.token(Part::Symbol, name..name + arg.trim().len());
                at += arg.len() + 1;
            }
            self.out.token(Part::ParamEnd, end..after);
        } else {
            self.out.token(Part::Arguments, name_end..after);
            self.mixin_args(params.start, params.end);
        }
        after
    }
}
