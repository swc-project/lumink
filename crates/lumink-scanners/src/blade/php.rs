//! Expression boundaries inside a view. Brace echoes and raw blocks have
//! already been delimited by Blade. Only directive arguments balance PHP
//! parentheses, and only PHP tags can end in a line comment.

use memchr::memchr3;

use super::{Part, Sink, ascii, code};

#[derive(Clone, Copy)]
pub(super) enum Stop {
    End,
    Argument,
    Tag,
}

#[derive(Clone, Copy)]
pub(super) enum Call {
    Function,
    Method,
    Nullsafe,
    Static,
}

#[derive(Clone, Copy)]
pub(super) enum Token<'s> {
    Variable { this: bool },
    Dollar,
    String(u8),
    QuoteStart,
    QuoteEnd,
    Escape,
    Comment(u8),
    CommentMark,
    Number { radix: u8, float: bool },
    Period,
    Word(&'s str),
    Class,
    Constructor,
    Property,
    ClassConstant(&'s str),
    Call(Call),
    Callable(Call, &'s str),
    ArgumentStart,
    ArgumentEnd,
    Symbol(&'s str),
}

pub(super) fn scan<'s>(
    source: &'s str,
    start: usize,
    stop: Stop,
    sink: &mut impl Sink<Part<'s>>,
) -> usize {
    sink.open(Part::Php, start);
    let end = Scanner {
        source,
        bytes: source.as_bytes(),
        at: start,
        sink: sink.region(0, Part::Code),
        depth: 0,
        calls: Vec::new(),
    }
    .expression(stop);
    sink.close(end);
    end
}

struct Scanner<'s, S> {
    source: &'s str,
    bytes: &'s [u8],
    at: usize,
    sink: S,
    depth: usize,
    // Only calls, not grouping parentheses, need a surrounding TextMate layer.
    calls: Vec<usize>,
}

fn name_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || !b.is_ascii()
}

fn name_end(bytes: &[u8], mut at: usize) -> usize {
    // PHP accepts all non-ASCII bytes in a name, including UTF-8 continuations.
    loop {
        at += ascii::word_len(&bytes[at..]);
        if bytes.get(at).is_none_or(u8::is_ascii) {
            return at;
        }
        at += 1;
    }
}

impl<'s, S: Sink<Token<'s>>> Scanner<'s, S> {
    fn expression(mut self, stop: Stop) -> usize {
        while let Some(&byte) = self.bytes.get(self.at) {
            let tail = &self.bytes[self.at..];
            match byte {
                b')' if self.depth == 0 && matches!(stop, Stop::Argument) => break,
                b'?' if matches!(stop, Stop::Tag) && tail.starts_with(b"?>") => break,
                b'\'' | b'"' | b'`' => self.string(byte),
                b'/' if tail.starts_with(b"/*") => self.comment(b'*', stop),
                b'/' if tail.starts_with(b"//") => self.comment(b'/', stop),
                b'#' if !tail.starts_with(b"#[") => self.comment(b'#', stop),
                b'$' => self.variable(),
                b'(' => {
                    self.depth += 1;
                    self.symbol(1);
                }
                b')' => {
                    if self.calls.last() == Some(&self.depth) {
                        self.calls.pop();
                        self.emit(Token::ArgumentEnd, self.at + 1);
                        self.sink.close(self.at);
                    } else {
                        self.symbol(1);
                    }
                    self.depth = self.depth.saturating_sub(1);
                }
                b'.' if tail.get(1).is_some_and(u8::is_ascii_digit) => self.number(),
                b'0'..=b'9' => self.number(),
                b'-' if tail.starts_with(b"->") => self.member(Call::Method, 2),
                b'?' if tail.starts_with(b"?->") => self.member(Call::Nullsafe, 3),
                b':' if tail.starts_with(b"::") => self.member(Call::Static, 2),
                b if name_start(b) => self.word(),
                b if b.is_ascii_whitespace() => self.at += 1,
                _ => self.symbol(operator_width(tail)),
            }
        }
        for _ in self.calls {
            self.sink.close(self.at);
        }
        self.at
    }

    fn emit(&mut self, role: Token<'s>, end: usize) {
        self.sink.token(role, self.at..end);
        self.at = end;
    }

    fn symbol(&mut self, width: usize) {
        let end = self.at + width;
        self.emit(Token::Symbol(&self.source[self.at..end]), end);
    }

    fn variable(&mut self) {
        let start = self.at;
        while self.bytes.get(self.at) == Some(&b'$') {
            self.at += 1;
        }
        let end = name_end(self.bytes, self.at);
        let this = &self.source[self.at..end] == "this";
        self.sink.token(Token::Variable { this }, start..end);
        self.sink.token(Token::Dollar, start..self.at);
        self.at = end;
    }

    fn string(&mut self, quote: u8) {
        self.sink.open(Token::String(quote), self.at);
        self.emit(Token::QuoteStart, self.at + 1);
        while let Some(delta) = memchr3(quote, b'\\', b'$', &self.bytes[self.at..]) {
            self.at += delta;
            let b = self.bytes[self.at];
            let next = self.bytes.get(self.at + 1).copied();
            if b == quote {
                self.emit(Token::QuoteEnd, self.at + 1);
                self.sink.close(self.at);
                return;
            }
            if b == b'\\' && (quote != b'\'' || matches!(next, Some(b'\\' | b'\''))) {
                self.emit(Token::Escape, ascii::next_char(self.source, self.at + 1));
            } else if b == b'$' && quote != b'\'' && next.is_some_and(name_start) {
                self.variable();
            } else {
                self.at += 1;
            }
        }
        self.at = self.bytes.len();
        self.sink.close(self.at);
    }

    fn comment(&mut self, marker: u8, stop: Stop) {
        let start = self.at;
        let end = if marker == b'*' {
            code::block_comment_end(self.bytes, start, false)
        } else if matches!(stop, Stop::Tag) {
            // Stop at the next tag end without revisiting the rest of the
            // line for each of several inline PHP snippets on the same line.
            let mut pos = start;
            loop {
                let Some(n) = memchr3(b'\r', b'\n', b'?', &self.bytes[pos..]) else {
                    break self.bytes.len();
                };
                pos += n;
                if self.bytes[pos] != b'?' || self.bytes.get(pos + 1) == Some(&b'>') {
                    break pos;
                }
                pos += 1;
            }
        } else {
            start + ascii::line_end(&self.bytes[start..])
        };
        self.emit(Token::Comment(marker), end);
        let width = if marker == b'#' { 1 } else { 2 };
        self.sink.token(Token::CommentMark, start..start + width);
        if marker == b'*' && self.bytes[start + 2..end].ends_with(b"*/") {
            self.sink.token(Token::CommentMark, end - 2..end);
        }
    }

    fn number(&mut self) {
        let start = self.at;
        let end = code::number_end(self.bytes, start, false);
        let number = &self.bytes[start..end];
        let radix = match number {
            [b'0', b'x' | b'X', ..] => 16,
            [b'0', b'b' | b'B', ..] => 2,
            [b'0', b'o' | b'O', ..] => 8,
            _ => 10,
        };
        let float = radix == 10 && memchr3(b'.', b'e', b'E', number).is_some();
        self.emit(Token::Number { radix, float }, end);
        if float && let Some(dot) = memchr::memchr(b'.', number) {
            self.sink.token(Token::Period, start + dot..start + dot + 1);
        }
    }

    fn word(&mut self) {
        let end = name_end(self.bytes, self.at);
        let word = &self.source[self.at..end];
        let next = end + ascii::skip_spaces(&self.bytes[end..]);
        let tail = &self.bytes[next..];
        if word == "new" && tail.first().copied().is_some_and(name_start) {
            self.emit(Token::Word(word), end);
            self.at = next;
            self.emit(Token::Constructor, name_end(self.bytes, next));
        } else if tail.starts_with(b"::") {
            self.emit(Token::Class, end);
        } else if tail.starts_with(b"(")
            && !matches!(
                word,
                "if" | "else"
                    | "elseif"
                    | "foreach"
                    | "for"
                    | "while"
                    | "switch"
                    | "match"
                    | "echo"
                    | "return"
                    | "function"
                    | "fn"
                    | "catch"
                    | "include"
                    | "require"
            )
        {
            self.call(Call::Function, self.at, end, next);
        } else {
            self.emit(Token::Word(word), end);
        }
    }

    fn member(&mut self, call: Call, width: usize) {
        let next = self.at + width;
        let start = next + ascii::skip_spaces(&self.bytes[next..]);
        if !self.bytes.get(start).copied().is_some_and(name_start) {
            self.symbol(width);
            return;
        }
        let end = name_end(self.bytes, start);
        let open = end + ascii::skip_spaces(&self.bytes[end..]);
        if self.bytes.get(open) == Some(&b'(') {
            self.call(call, start, end, open);
        } else {
            self.symbol(width);
            self.at = start;
            let role = if matches!(call, Call::Static) {
                Token::ClassConstant(&self.source[start..end])
            } else {
                Token::Property
            };
            self.emit(role, end);
        }
    }

    fn call(&mut self, kind: Call, start: usize, end: usize, open: usize) {
        let wrap = self.calls.len() < 48;
        if wrap {
            self.sink.open(Token::Call(kind), self.at);
        }
        if start != self.at {
            self.symbol(if matches!(kind, Call::Nullsafe) { 3 } else { 2 });
        }
        self.at = start;
        self.emit(Token::Callable(kind, &self.source[start..end]), end);
        self.at = open;
        self.depth += 1;
        if wrap {
            self.calls.push(self.depth);
            self.emit(Token::ArgumentStart, open + 1);
        } else {
            self.symbol(1);
        }
    }
}

fn operator_width(tail: &[u8]) -> usize {
    match tail.get(..3) {
        Some(b"===" | b"!==" | b"??=" | b"**=" | b"<<=" | b">>=" | b"<=>" | b"...") => 3,
        _ => match tail.get(..2) {
            Some(
                b"==" | b"!=" | b"??" | b"=>" | b"&&" | b"||" | b"<=" | b">=" | b"<>" | b"++"
                | b"--" | b"**" | b"<<" | b">>" | b".=" | b"+=" | b"-=" | b"*=" | b"/=" | b"%="
                | b"&=" | b"|=" | b"^=" | b"#[",
            ) => 2,
            _ => 1,
        },
    }
}
