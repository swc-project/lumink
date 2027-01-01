//! HTML text and tags interleaved with Razor transitions. The tag scanner
//! owns quoted values, so a C# string inside an expression can use the same
//! quote as its surrounding attribute.

use memchr::{memchr, memchr2, memchr3, memmem};

use super::{Part, Scanner, Sink};
use crate::{ascii, code, stylesheet};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Markup {
    Document,
    Section,
    Element,
    Line,
}

// Event names and format strings in @bind modifiers are literal HTML.
fn binds_expression(name: &str) -> bool {
    match name.split_once(':') {
        Some((_, "event" | "format")) => false,
        _ => {
            matches!(name, "@key" | "@ref" | "@attributes" | "@rendermode")
                || name.starts_with("@on")
                || name.starts_with("@bind")
        }
    }
}

enum Tag {
    Open,
    Close,
    Empty,
}

pub(super) fn normalized_tag<'a>(name: &'a str, buffer: &'a mut [u8; 12]) -> &'a str {
    ascii::lowercase(name, buffer).unwrap_or(name)
}

impl<'src, S: Sink<Part<'src>>> stylesheet::Host<'src> for Scanner<'src, '_, S> {
    type Token = Part<'src>;
    type Output = S;

    fn output(&mut self) -> &mut S {
        self.sink
    }

    fn wrap(fragment: stylesheet::CssFragment<'src>) -> Part<'src> {
        Part::Css(fragment)
    }
}

impl<'src, S: Sink<Part<'src>>> Scanner<'src, '_, S> {
    pub(super) fn markup(&mut self, mut at: usize, mode: Markup, depth: usize) -> usize {
        let mut elements = 0usize;
        while at < self.bytes.len() {
            if matches!(mode, Markup::Document | Markup::Element) {
                let Some(delta) = memchr3(b'<', b'@', b'&', &self.bytes[at..]) else {
                    return self.bytes.len();
                };
                at += delta;
            }
            match self.bytes[at] {
                b'<' if self.is_tag(at) => {
                    let (end, tag) = self.tag(at, mode == Markup::Element, depth);
                    at = end;
                    if mode == Markup::Element {
                        match tag {
                            Tag::Open => elements += 1,
                            Tag::Close => elements = elements.saturating_sub(1),
                            Tag::Empty => {}
                        }
                        if elements == 0 {
                            break;
                        }
                    }
                }
                b'@' => at = self.transition(at, false, depth),
                b'&' => at = self.entity(at),
                b'}' if mode == Markup::Section => break,
                b'\n' | b'\r' if mode == Markup::Line => break,
                _ => at += 1,
            }
        }
        at
    }

    pub(super) fn is_tag(&self, start: usize) -> bool {
        let tail = &self.bytes[start + 1..];
        let name = tail.strip_prefix(b"/").unwrap_or(tail);
        name.first().is_some_and(u8::is_ascii_alphabetic)
            || tail.starts_with(b"!--")
            || tail
                .get(..8)
                .is_some_and(|s| s.eq_ignore_ascii_case(b"!doctype"))
    }

    fn tag(&mut self, start: usize, in_code: bool, depth: usize) -> (usize, Tag) {
        if self.bytes[start..].starts_with(b"<!--") {
            return (self.html_comment(start), Tag::Empty);
        }
        if self.bytes[start + 1] == b'!' {
            return (self.doctype(start), Tag::Empty);
        }
        let closing = self.bytes[start + 1] == b'/';
        let begin = start + 1 + usize::from(closing);
        let mut at = code::ident_end(self.source, begin, b".-:");
        let name = &self.source[begin..at];
        if in_code && name == "text" && self.bytes.get(at) == Some(&b'>') {
            self.sink.token(Part::TextTag(closing), start..at + 1);
            return (at + 1, if closing { Tag::Close } else { Tag::Open });
        }
        let void = in_code
            && matches!(
                normalized_tag(name, &mut [0; 12]),
                "area"
                    | "base"
                    | "br"
                    | "col"
                    | "embed"
                    | "hr"
                    | "img"
                    | "input"
                    | "link"
                    | "meta"
                    | "param"
                    | "source"
                    | "track"
                    | "wbr"
            );
        let raw = name.eq_ignore_ascii_case("script") || name.eq_ignore_ascii_case("style");
        if raw && !closing {
            if S::SCOPES {
                let before = self.source[..start].trim_end_matches([' ', '\t']);
                if before.len() != start && (before.is_empty() || before.ends_with(['\r', '\n'])) {
                    self.sink.token(
                        Part::Script(crate::html::Token::EmbeddedLeading.into()),
                        before.len()..start,
                    );
                }
            }
            self.sink.open(Part::EmbeddedHtml, start);
        }
        let group = !in_code || void || raw;
        if group {
            self.sink.open(Part::Tag(name, closing), start);
        }
        self.sink.token(Part::TagBegin, start..begin);
        if S::SCOPES && raw && closing {
            let token = if name.eq_ignore_ascii_case("style") {
                crate::html::Token::StyleEnd
            } else {
                crate::html::Token::ScriptEnd
            };
            self.sink
                .token(Part::Script(token.into()), start..start + 1);
        }
        self.sink.token(Part::TagName, begin..at);
        let mut empty = void;
        loop {
            at = self.spaces(at);
            match self.bytes.get(at) {
                None | Some(b'<') => break,
                Some(b'>') => {
                    self.sink.token(Part::TagEnd, at..at + 1);
                    at += 1;
                    break;
                }
                Some(b'/') if self.bytes.get(at + 1) == Some(&b'>') => {
                    self.sink.token(Part::TagEnd, at..at + 2);
                    at += 2;
                    empty = true;
                    break;
                }
                Some(b'@') if matches!(self.bytes.get(at + 1), Some(b'*' | b'(')) => {
                    at = self.transition(at, true, depth);
                }
                _ => at = self.attribute(at, depth),
            }
        }
        if group {
            self.sink.close(at);
        }
        if raw && !closing {
            if !empty {
                at = self.raw_text(at, name, depth);
            }
            self.sink.close(at);
            return (at, Tag::Empty);
        }
        let tag = if empty {
            Tag::Empty
        } else if closing {
            Tag::Close
        } else {
            Tag::Open
        };
        (at, tag)
    }

    // Script and style bodies can contain '<', '}' and quoted markup. Only
    // a matching end tag returns to the enclosing section or statement.
    fn raw_text(&mut self, start: usize, name: &'src str, depth: usize) -> usize {
        self.sink.open(Part::RawText(name), start);
        let bytes = self.bytes;
        let boundary = |mut at: usize| {
            while let Some(delta) = memchr2(b'<', b'@', &bytes[at..]) {
                at += delta;
                if bytes[at] == b'@' {
                    return at;
                }
                if let Some(tail) = bytes[at..].strip_prefix(b"</")
                    && tail
                        .get(..name.len())
                        .is_some_and(|tag| tag.eq_ignore_ascii_case(name.as_bytes()))
                    && tail
                        .get(name.len())
                        .is_none_or(|c| *c == b'>' || c.is_ascii_whitespace())
                {
                    return at;
                }
                at += 1;
            }
            bytes.len()
        };
        let end = if name.eq_ignore_ascii_case("style") {
            stylesheet::embedded(self.source, start, self, boundary, |host, at| {
                (bytes.get(at) == Some(&b'@')).then(|| host.transition(at, true, depth))
            })
        } else {
            let mut from = start;
            loop {
                let at = boundary(from);
                if from < at {
                    crate::markup::js_statements(self.source, from..at, self.sink, Part::Script);
                }
                if bytes.get(at) != Some(&b'@') {
                    break at;
                }
                from = self.transition(at, true, depth);
            }
        };
        self.sink.close(end);
        if end == self.bytes.len() {
            end
        } else {
            self.tag(end, false, depth).0
        }
    }

    fn attribute(&mut self, start: usize, depth: usize) -> usize {
        let name_end = code::ident_end(self.source, start, b"@.:-");
        if name_end == start {
            return ascii::next_char(self.source, start);
        }
        let name = &self.source[start..name_end];
        let binding = name.starts_with('@');
        self.sink.open(Part::Attribute(name), start);
        self.sink
            .token(Part::AttributeName(binding), start..name_end);
        let mut at = name_end;
        let equal = self.spaces(at);
        if self.bytes.get(equal) == Some(&b'=') {
            self.sink.token(Part::Equals, equal..equal + 1);
            at = self.spaces(equal + 1);
            at = self.value(at, binding && binds_expression(name), depth);
        }
        self.sink.close(at);
        at
    }

    fn value(&mut self, start: usize, binding: bool, depth: usize) -> usize {
        let quote = match self.bytes.get(start) {
            Some(c @ (b'\'' | b'"')) => *c,
            _ => 0,
        };
        self.sink.open(Part::Quoted(quote), start);
        let mut text = start;
        if quote != 0 {
            self.sink.token(Part::QuoteBegin, start..start + 1);
            text += 1;
        }
        let content = text;
        let mut at = text;
        loop {
            if quote != 0 {
                let Some(delta) = memchr3(quote, b'@', b'&', &self.bytes[at..]) else {
                    at = self.bytes.len();
                    break;
                };
                at += delta;
            }
            let Some(&c) = self.bytes.get(at) else { break };
            if quote != 0 && c == quote {
                break;
            }
            if quote == 0
                && (c.is_ascii_whitespace()
                    || matches!(c, b'<' | b'>')
                    || self.bytes[at..].starts_with(b"/>"))
            {
                break;
            }
            if matches!(c, b'@' | b'&') {
                self.sink.token(Part::Value, text..at);
                at = if c == b'@' {
                    self.transition(at, true, depth)
                } else {
                    self.entity(at)
                };
                text = at;
            } else {
                at += 1;
            }
        }
        // An explicit transition or entity already split the attribute.
        // Only an intact bound value forms an implicit C# expression.
        if binding && text == content && text < at {
            self.sink.token(Part::Code, text..at);
            self.code(text..at);
        } else {
            self.sink.token(Part::Value, text..at);
        }
        if quote != 0 && at < self.bytes.len() {
            self.sink.token(Part::QuoteEnd, at..at + 1);
            at += 1;
        }
        self.sink.close(at);
        at
    }

    fn entity(&mut self, start: usize) -> usize {
        let begin = start + 1;
        let numeric = self.bytes.get(begin) == Some(&b'#');
        let content = begin + usize::from(numeric);
        let end = content + ascii::word_len(&self.bytes[content..]);
        if end == content || self.bytes.get(end) != Some(&b';') {
            return begin;
        }
        self.sink
            .token(Part::Entity(&self.source[begin..end]), start..end + 1);
        self.sink.token(Part::EntityMark, start..begin);
        if !numeric {
            self.sink.token(Part::EntityMark, end..end + 1);
        }
        end + 1
    }

    fn html_comment(&mut self, start: usize) -> usize {
        let body = start + 4;
        let close = memmem::find(&self.bytes[body..], b"-->").map(|n| body + n);
        let end = close.map_or(self.bytes.len(), |at| at + 3);
        self.sink.token(Part::HtmlComment, start..end);
        self.sink.token(Part::HtmlCommentMark, start..body);
        if let Some(at) = close {
            self.sink.token(Part::HtmlCommentMark, at..end);
        }
        end
    }

    fn doctype(&mut self, start: usize) -> usize {
        let name_end = start + 9;
        let close = memchr(b'>', &self.bytes[name_end..]).map(|n| name_end + n);
        let end = close.map_or(self.bytes.len(), |at| at + 1);
        self.sink.token(Part::Doctype, start..end);
        self.sink.token(Part::TagBegin, start..start + 2);
        self.sink.token(Part::DoctypeName, start + 2..name_end);
        let content = self.spaces(name_end);
        self.sink
            .token(Part::DoctypeValue, content..close.unwrap_or(end));
        if let Some(at) = close {
            self.sink.token(Part::TagEnd, at..end);
        }
        end
    }
}
