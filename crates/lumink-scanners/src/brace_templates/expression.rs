//! Handlebars expressions are flat from the projection's perspective.
//! A parenthesis resets the helper position without pushing a parser frame.

use memchr::{memchr, memchr2, memmem};

use super::{Argument, Part, Tag, spaces};
use crate::{
    ascii,
    markup::{self, Place},
    projection::Sink,
};

pub(super) fn scan<'s, S: Sink<Part<'s>>>(source: &'s str, sink: &mut S) {
    let mut skip_slashes = 0;
    markup::scan(source, sink, Part::Html, b"{\\", |at, place, sink| {
        if let Place::Tag { name, .. } = place {
            sink.token(Part::Element(name), at..at + name.len());
            return Some(at + name.len());
        }
        let tail = &source.as_bytes()[at..];
        if tail.starts_with(b"{{") {
            return Some(Expression { source, sink }.statement(at));
        }
        if matches!(place, Place::Attribute { .. }) {
            if tail.starts_with(b"as")
                && let Some(end) = parameters(source, at, sink)
            {
                return Some(end);
            }
            if S::SCOPES
                && let Some(end) = attribute_key(source, at, sink)
            {
                return Some(end);
            }
        }
        if tail.first() != Some(&b'\\') || at < skip_slashes {
            return None;
        }
        // Only backslashes immediately preceding a mustache are escapes.
        // Skip a rejected run in one pass, leaving HTML in charge of the rest.
        let count = tail.iter().take_while(|&&c| c == b'\\').count();
        skip_slashes = at + count;
        let braces = &tail[count..];
        if !braces.starts_with(b"{{") {
            return None;
        }
        let mut end = at;
        for _ in 0..count / 2 {
            sink.token(Part::EscapedOpener, end..end + 2);
            end += 2;
        }
        if count % 2 != 0 {
            let stop = end + 3 + usize::from(braces.starts_with(b"{{{"));
            sink.token(Part::EscapedOpener, end..stop);
            end = stop;
        }
        Some(end)
    });
}

struct Expression<'s, 'a, S> {
    source: &'s str,
    sink: &'a mut S,
}

#[derive(Clone, Copy, PartialEq)]
enum Position {
    Head,
    FirstBlockArgument,
    Subexpression,
    Value,
}

impl<'s, S: Sink<Part<'s>>> Expression<'s, '_, S> {
    fn statement(&mut self, start: usize) -> usize {
        let b = self.source.as_bytes();
        let marker = start + 2 + usize::from(b.get(start + 2) == Some(&b'~'));
        let tail = &b[marker..];
        let raw = tail.starts_with(b"{{");
        let triple = !raw && tail.starts_with(b"{");
        let (tag, body) = match tail {
            [b'!', b'<', c, ..] if c.is_ascii_whitespace() => (Tag::Layout, marker + 2),
            [b'!', ..] => return self.comment(start, marker),
            [b'#', b'>', ..] => (Tag::PartialBlock, marker + 2),
            [b'#', b'*', ..] => (Tag::Sigiled, marker + 2),
            [b'#', ..] => (Tag::Start, marker + 1),
            [b'/', ..] => (Tag::End, marker + 1),
            [b'>', ..] => (Tag::Partial, marker + 1),
            [b'&' | b'^', ..] => (Tag::Sigiled, marker + 1),
            [b'{', b'{', ..] => (Tag::Raw, marker + 2),
            [b'{', ..] => (Tag::Inline, marker + 1),
            _ if tail.starts_with(b"else")
                && tail
                    .get(4)
                    .is_none_or(|c| c.is_ascii_whitespace() || matches!(c, b'~' | b'}')) =>
            {
                (Tag::Else, marker)
            }
            _ => (Tag::Inline, marker),
        };
        self.sink.open(Part::Statement(tag), start);
        match tag {
            Tag::Start | Tag::PartialBlock | Tag::End => {
                self.sink.token(Part::CompoundBrace, start..marker + 1);
                self.sink.token(Part::BracePrefix, start..start + 2);
                self.sink.token(Part::Control, start + 2..marker + 1);
                if body > marker + 1 {
                    self.sink.token(Part::Control, marker + 1..body);
                    self.sink.token(Part::Sigil, marker + 1..body);
                }
            }
            Tag::Partial => {
                self.sink.token(Part::BracePrefix, start..body);
                self.sink.token(Part::CompoundBrace, start..marker);
                self.sink.token(Part::Sigil, marker..body);
            }
            Tag::Sigiled => {
                self.sink.token(Part::Brace, start..marker);
                self.sink.token(Part::Sigil, marker..body);
            }
            Tag::Layout => self.sink.token(Part::LayoutBrace, start..body),
            _ => self.sink.token(Part::Brace, start..body),
        }
        let close: &[u8] = if raw {
            b"}}}}"
        } else if triple {
            b"}}}"
        } else {
            b"}}"
        };
        let mut arguments = body;
        if tag == Tag::Else {
            arguments += 4;
            self.sink.token(Part::Control, body..arguments);
            self.sink.token(Part::Variable, body..arguments);
            let next = spaces(b, arguments);
            let role = if next == b.len() || closing_len(&b[next..], close).is_some() {
                Part::Keyword
            } else {
                Part::Function
            };
            self.sink.token(role, body..arguments);
            self.sink.open(Part::Condition, arguments);
        }
        let stop = self.arguments(tag, arguments, close);
        if tag == Tag::Else {
            self.sink.close(stop);
        }
        let end = stop + closing_len(&b[stop..], close).unwrap_or_default();
        let brace = if tag == Tag::Layout {
            Part::LayoutBrace
        } else {
            Part::Brace
        };
        self.sink.token(brace, stop..end);
        self.sink.close(end);
        if !raw {
            return end;
        }

        let name = spaces(b, body);
        let limit = word_end(b, name);
        // A closing marker cannot occur inside a raw helper name. Treat a
        // malformed bracket path as a normal expression so repeated closing
        // candidates never rescan one another's names.
        if limit == name || b[name] == b'/' || b[name..limit].contains(&b'{') {
            return end;
        }
        self.raw_body(end, &self.source[name..limit])
    }

    fn comment(&mut self, start: usize, marker: usize) -> usize {
        let b = self.source.as_bytes();
        let long = b[marker..].starts_with(b"!--");
        let mut pos = marker + if long { 3 } else { 1 };
        let mut end = b.len();
        while let Some(i) = memchr(b'}', &b[pos..]) {
            pos += i;
            if b[pos..].starts_with(b"}}")
                && (!long
                    || (pos >= marker + 5
                        && (b[..pos].ends_with(b"--") || b[..pos].ends_with(b"--~"))))
            {
                end = pos + 2;
                break;
            }
            pos += 1;
        }
        self.sink.token(Part::Comment, start..end);
        pos = marker + 1;
        while let Some(i) = memchr(b'@', &b[pos..end]) {
            pos += i;
            let stop = pos + 1 + ascii::word_len(&b[pos + 1..end]);
            self.sink.token(Part::Annotation, pos..stop);
            pos = stop;
        }
        end
    }

    // Only a matching quadruple closing tag terminates a raw block.
    fn raw_body(&mut self, start: usize, name: &str) -> usize {
        let b = self.source.as_bytes();
        for delta in memmem::find_iter(&b[start..], b"{{{{") {
            let begin = start + delta;
            let slash = spaces(b, begin + 4 + usize::from(b.get(begin + 4) == Some(&b'~')));
            if b.get(slash) != Some(&b'/') {
                continue;
            }
            let from = spaces(b, slash + 1);
            if !b[from..].starts_with(name.as_bytes()) {
                continue;
            }
            let to = from + name.len();
            let close = spaces(b, to);
            let Some(len) = closing_len(&b[close..], b"}}}}") else {
                continue;
            };
            self.sink.token(Part::LiteralBody, start..begin);
            self.sink
                .token(Part::Statement(Tag::Inline), begin..close + len);
            self.sink.token(Part::Brace, begin..begin + 4);
            self.sink.token(Part::Argument(Argument::Name), slash..to);
            self.sink.token(Part::Function, from..to);
            self.sink.token(Part::Brace, close..close + len);
            return close + len;
        }
        self.sink.token(Part::LiteralBody, start..b.len());
        b.len()
    }

    fn arguments(&mut self, tag: Tag, mut at: usize, close: &[u8]) -> usize {
        let b = self.source.as_bytes();
        let mut position = Position::Head;
        loop {
            at = spaces(b, at);
            let Some(&c) = b.get(at) else { return at };
            if closing_len(&b[at..], close).is_some() {
                return at;
            }
            match c {
                b'\'' | b'"' => at = self.string(at),
                b'(' | b')' => {
                    self.sink.token(Part::Paren, at..at + 1);
                    at += 1;
                    position = if c == b'(' {
                        Position::Subexpression
                    } else {
                        Position::Value
                    };
                    continue;
                }
                b'=' | b'|' => {
                    let role = if c == b'=' { Part::Equals } else { Part::Pipe };
                    self.sink.token(role, at..at + 1);
                    at += 1;
                }
                b'a' if b[at..].starts_with(b"as")
                    && let Some(end) = parameters(self.source, at, self.sink) =>
                {
                    at = end
                }
                _ => {
                    let end = word_end(b, at);
                    if end == at {
                        at = ascii::next_char(self.source, at);
                        continue;
                    }
                    self.word(at, end, tag, position);
                    at = end;
                    position = if tag == Tag::Start && position == Position::Head {
                        Position::FirstBlockArgument
                    } else {
                        Position::Value
                    };
                    continue;
                }
            }
            position = Position::Value;
        }
    }

    fn string(&mut self, start: usize) -> usize {
        let b = self.source.as_bytes();
        let quote = b[start];
        self.sink.open(Part::Quoted(quote), start);
        self.sink.token(Part::QuoteBegin, start..start + 1);
        let mut at = start + 1;
        while let Some(i) = memchr2(quote, b'\\', &b[at..]) {
            at += i;
            if b[at] == quote {
                self.sink.token(Part::QuoteEnd, at..at + 1);
                self.sink.close(at + 1);
                return at + 1;
            }
            let end = ascii::next_char(self.source, at + 1);
            self.sink.token(Part::Escape, at..end);
            at = end;
        }
        self.sink.close(b.len());
        b.len()
    }

    fn word(&mut self, start: usize, end: usize, tag: Tag, position: Position) {
        let b = self.source.as_bytes();
        let name = &self.source[start..end];
        let next = b.get(spaces(b, end)).copied();
        let head = position == Position::Head;
        let arg = match (position, tag) {
            (Position::Head, Tag::Start | Tag::End) => Argument::Control,
            (Position::Head, Tag::Sigiled) => Argument::Value,
            (Position::Head, Tag::Layout) => Argument::Layout,
            _ if next == Some(b'=') => Argument::Key,
            (Position::Head | Position::FirstBlockArgument, _) => Argument::Name,
            _ => Argument::Value,
        };
        if head || (tag != Tag::Else && name != ".") {
            self.sink.token(Part::Argument(arg), start..end);
        }
        if matches!(arg, Argument::Key) {
            self.sink.token(Part::Property, start..end);
            self.sink.token(Part::Variable, start..end);
            return;
        }
        let helper = (head || position == Position::Subexpression)
            && next.is_some_and(|c| !matches!(c, b')' | b'}' | b'~' | b'|'));
        match name {
            "true" | "false" => self.sink.token(Part::Boolean, start..end),
            "null" | "undefined" => self.sink.token(Part::Constant, start..end),
            _ if number(name) => self.sink.token(Part::Number, start..end),
            _ if head && matches!(tag, Tag::Start | Tag::PartialBlock | Tag::End) => {
                self.sink.token(Part::Variable, start..end);
                self.sink.token(Part::Constructor, start..end);
                if matches!(
                    name,
                    "each" | "each-in" | "unless" | "with" | "in-element" | "let" | "if"
                ) {
                    self.sink.token(Part::Keyword, start..end);
                }
            }
            _ if head && tag == Tag::Else => self.sink.token(Part::Variable, start..end),
            _ if head && matches!(tag, Tag::Partial | Tag::Layout | Tag::Raw) => {
                self.sink.token(Part::Function, start..end);
            }
            _ => self.path(start, end, helper),
        }
    }

    fn path(&mut self, mut at: usize, end: usize, helper: bool) {
        let b = &self.source.as_bytes()[..end];
        let mut first = true;
        while at < end {
            if matches!(b[at], b'.' | b'/') {
                self.sink.token(Part::Dot, at..at + 1);
                at += 1;
                continue;
            }
            let start = at;
            while at < end && !matches!(b[at], b'.' | b'/') {
                if b[at] == b'[' {
                    at = bracket_end(b, at);
                } else {
                    at += 1;
                }
            }
            // The Glimmer query intends only the first segment to be a
            // variable. Its repeated identifier matcher also selects members.
            let part = if first {
                Part::Variable
            } else {
                Part::Property
            };
            self.sink.token(part, start..at);
            let word = &self.source[start..at];
            if word == "this" {
                self.sink.token(Part::Current, start..at);
            }
            if helper {
                self.sink.token(Part::Function, start..at);
            }
            if matches!(word, "yield" | "outlet" | "debugger") {
                self.sink.token(Part::Keyword, start..at);
            }
            first = false;
        }
    }
}

fn closing_len(bytes: &[u8], close: &[u8]) -> Option<usize> {
    if bytes.starts_with(close) {
        Some(close.len())
    } else if bytes
        .strip_prefix(b"~")
        .is_some_and(|rest| rest.starts_with(close))
        || (close.len() == 3 && bytes.starts_with(b"}~}}"))
    {
        Some(close.len() + 1)
    } else {
        None
    }
}

fn number(word: &str) -> bool {
    let unsigned = word.strip_prefix('-').unwrap_or(word);
    let (whole, decimal) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    !whole.is_empty()
        && whole.as_bytes().iter().all(u8::is_ascii_digit)
        && decimal.as_bytes().iter().all(u8::is_ascii_digit)
}

fn bracket_end(b: &[u8], mut at: usize) -> usize {
    at += 1;
    while at < b.len() {
        match b[at] {
            b']' => return at + 1,
            b'\\' if at + 1 < b.len() => at += 2,
            _ => at += 1,
        }
    }
    at
}

fn word_end(b: &[u8], mut at: usize) -> usize {
    while let Some(&ch) = b.get(at) {
        match ch {
            b'[' => at = bracket_end(b, at),
            b'(' | b')' | b'=' | b'|' | b'\'' | b'"' | b'{' | b'}' | b'~' | b',' => break,
            _ if ch.is_ascii_whitespace() => break,
            _ => at += 1,
        }
    }
    at
}

// Handlebars groups the name and equals sign, leaving the value to the HTML host.
fn attribute_key<'s>(source: &'s str, at: usize, sink: &mut impl Sink<Part<'s>>) -> Option<usize> {
    let bytes = source.as_bytes();
    let end = at + crate::html::name_len(&bytes[at..]);
    let equal = spaces(bytes, end);
    if end == at || bytes.get(equal) != Some(&b'=') {
        return None;
    }
    let id = &source[at..end] == "id";
    sink.token(Part::AttributeKey(id), at..equal + 1);
    sink.token(Part::AttributeName(id), at..end);
    Some(end)
}

fn parameters<'s>(source: &'s str, at: usize, sink: &mut impl Sink<Part<'s>>) -> Option<usize> {
    let b = source.as_bytes();
    let mut pos = spaces(b, at + 2);
    if b.get(pos) != Some(&b'|') {
        return None;
    }
    sink.token(Part::Argument(Argument::Binding), at..at + 2);
    sink.token(Part::Keyword, at..at + 2);
    sink.token(Part::Pipe, pos..pos + 1);
    pos += 1;
    loop {
        pos = spaces(b, pos);
        if b.get(pos) == Some(&b'|') {
            sink.token(Part::Pipe, pos..pos + 1);
            return Some(pos + 1);
        }
        let end = crate::code::ident_end(source, pos, b"-_$");
        if end == pos {
            return Some(pos);
        }
        sink.token(Part::Argument(Argument::Value), pos..end);
        sink.token(Part::Variable, pos..end);
        pos = end;
    }
}
