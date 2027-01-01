mod directive;

use std::ops::Range;

use memchr::{memchr, memmem};

use super::{BindingTemplate, Part, Token, Vue, Wxml, component};
use crate::{
    html,
    markup::{self, Place, Visitor},
    projection::Sink,
};

pub(super) fn scan<'s>(language: BindingTemplate, source: &'s str, sink: &mut impl Sink<Part<'s>>) {
    let mut host = Host {
        language,
        source,
        sink,
        tag: None,
        templates: 0,
        verbatim: None,
        wxs: None,
        value_end: source.len(),
        text_end: source.len(),
        bindings: markup::Bindings::default(),
    };
    html::document(source, &mut host);
    if let Some(start) = host.wxs {
        host.script(start..source.len());
    }
    if host.templates > 0 {
        host.sink.close(source.len());
    }
}

// Only the current tag needs a frame. The body of the outer template spans
// many tags, including nested <template> fragments and slot declarations.
struct Host<'s, 'out, S> {
    language: BindingTemplate,
    source: &'s str,
    sink: &'out mut S,
    tag: Option<Tag<'s>>,
    templates: usize,
    verbatim: Option<(&'s str, usize)>,
    wxs: Option<usize>,
    value_end: usize,
    text_end: usize,
    bindings: markup::Bindings,
}

struct Tag<'s> {
    name: &'s str,
    closing: bool,
    depth: usize,
    body: bool,
    attribute: WxAttribute,
}

impl Tag<'_> {
    fn section(&self) -> bool {
        matches!(self.name, "template" | "style" | "script")
    }

    fn vue_edges(&self) -> bool {
        self.section() || (!self.closing && component(self.name))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum WxAttribute {
    Plain,
    Special,
    Directive,
    Id,
    Event,
}

impl WxAttribute {
    fn classify(name: &str) -> Self {
        if name == "id" {
            Self::Id
        } else if matches!(name, "module" | "src" | "is" | "slot") {
            Self::Special
        } else if ["bind", "catch", "capture-bind", "capture-catch", "mut-bind"]
            .iter()
            .any(|prefix| {
                name.strip_prefix(prefix)
                    .is_some_and(|s| !s.trim_start_matches(':').is_empty())
            })
        {
            Self::Event
        } else if matches!(name, "bind" | "catch")
            || ["wx:", "data-", "mark:", "model:"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
        {
            Self::Directive
        } else {
            Self::Plain
        }
    }
}

impl<'s, S: Sink<Part<'s>>> Visitor<'s> for Host<'s, '_, S> {
    fn triggers(&self) -> &[u8] {
        if self.wxs.is_some() { b"<&" } else { b"{" }
    }

    fn text(&mut self, range: Range<usize>) {
        if S::SCOPES || self.language != Wxml || self.wxs.is_some() || range.is_empty() {
            return;
        }
        let text = self.source[range.clone()].trim_ascii_start();
        let start = range.end - text.len();
        let end = start + text.trim_ascii_end().len();
        if start != end {
            self.sink.token(Part::WxText, start..end);
        }
    }

    fn body(&mut self, tag: &'s str, lang: Option<&'s str>, range: Range<usize>) {
        markup::element_body(self.source, tag, lang, range, self.sink, Part::Html);
    }

    fn inject(&mut self, at: usize, place: Place<'s>) -> Option<usize> {
        if self.verbatim.is_some() {
            return None;
        }
        match place {
            Place::Text => {
                // The first '<' or '&' in WXS may be a JavaScript operator.
                if let Some(start) = self.wxs.take() {
                    let tail = &self.source.as_bytes()[at..];
                    let end = memmem::find_iter(tail, b"</wxs")
                        .find(|i| {
                            tail.get(i + 5)
                                .is_none_or(|b| b.is_ascii_whitespace() || *b == b'>')
                        })
                        .map_or(self.source.len(), |i| at + i);
                    self.script(start..end);
                    return (end > at).then_some(end);
                }
                // After encountering a broken interpolation, restrict
                // lookahead to one text region at a time. Advancing this
                // limit monotonically avoids rescanning the same tail.
                if self.text_end <= at {
                    self.text_end = self.source[at..]
                        .find("</")
                        .map_or(self.source.len(), |n| at + n);
                }
                self.interpolation(at, self.text_end, true)
            }
            Place::Attribute { tag } if self.language == Vue => {
                let name = directive::name(&self.source[at..])?;
                if name == "v-pre" {
                    self.verbatim = Some((tag, 0));
                }
                Some(directive::scan(self.source, at, name, self.sink))
            }
            // Vue's compiler treats braces in ordinary attributes as
            // literal text. Only WXML supports string interpolation here.
            Place::Value { .. } if self.language == Wxml => {
                self.interpolation(at, self.value_end, false)
            }
            _ => None,
        }
    }
}

impl<'s, S: Sink<Part<'s>>> Host<'s, '_, S> {
    fn script(&mut self, mut range: Range<usize>) {
        range.start = range.end - self.source[range.clone()].trim_ascii_start().len();
        if !range.is_empty() {
            self.sink.token(Part::Wxs, range.clone());
            markup::wxs(self.source, range, self.sink, Part::Html);
        }
    }

    fn interpolation(&mut self, at: usize, limit: usize, text: bool) -> Option<usize> {
        let source = &self.source[..limit];
        if source.as_bytes().get(at..at + 2) != Some(b"{{") {
            return None;
        }
        let start = at + 2;
        // Treat the inner brace as a real JS delimiter. A brace in an
        // object literal, quoted string or comment cannot close this pair.
        let close = self.bindings.end(source, at + 1);
        let complete = source.as_bytes().get(close - 1..close + 1) == Some(b"}}");
        let mut end = close - usize::from(complete);
        if text
            && !complete
            && let Some(delta) = source[start..end].find("</")
        {
            end = start + delta;
            self.text_end = end;
        }
        self.sink.open(Part::Interpolation, at);
        self.sink.token(Part::InterpolationEdge(true), at..start);
        self.sink.open(Part::InterpolationBody, start);
        match self.language {
            Vue => markup::ts_expression(self.source, start..end, self.sink, Part::Html),
            Wxml => markup::expression(self.source, start..end, self.sink, Part::Html),
        }
        self.sink.close(end);
        let next = if complete { close + 1 } else { end };
        if complete {
            self.sink.token(Part::InterpolationEdge(false), end..next);
        }
        self.sink.close(next);
        Some(next)
    }

    fn enter_tag(&mut self, name: &'s str, closing: bool, start: usize) {
        if self.language == Vue && name == "template" && closing && self.templates > 0 {
            self.templates -= 1;
            if self.templates == 0 {
                self.sink.close(start);
            }
        }
        self.tag = Some(Tag {
            name,
            closing,
            depth: 0,
            body: false,
            attribute: WxAttribute::Plain,
        });
    }

    fn leave_tag(&mut self, tag: Tag<'s>, end: usize) {
        if self.language == Wxml {
            if tag.name == "wxs" && tag.body {
                self.wxs = Some(end);
            }
            return;
        }
        if tag.name == "template" && tag.body {
            if self.templates == 0 {
                self.sink.open(Part::TemplateBody, end);
            }
            self.templates += 1;
        }
        // v-pre suppresses expressions through the matching closing tag.
        // Count only starts of that same name so HTML void tags are harmless.
        if let Some((outer, depth)) = &mut self.verbatim
            && *outer == tag.name
        {
            if tag.closing {
                *depth = depth.saturating_sub(1);
            } else if tag.body && !void(tag.name) {
                *depth += 1;
            }
            if *depth == 0 {
                self.verbatim = None;
            }
        }
    }
}

fn void(name: &str) -> bool {
    matches!(
        name,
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
    )
}

impl<'s, S: Sink<Part<'s>>> Sink<Token<'s>> for Host<'s, '_, S> {
    const SCOPES: bool = S::SCOPES;

    fn open(&mut self, token: Token<'s>, start: usize) {
        if let Token::Tag(name, closing) = token {
            self.enter_tag(name, closing, start);
        }
        let mut part = Part::Html(token.into());
        if let Some(tag) = &mut self.tag {
            tag.depth += 1;
            if self.language == Wxml {
                match token {
                    Token::Attribute(name) => {
                        tag.attribute = WxAttribute::classify(name);
                        if tag.attribute == WxAttribute::Event {
                            part = Part::WxEvent;
                        }
                    }
                    Token::Quoted(quote) => {
                        // Cache the containing attribute boundary once, even
                        // when a value holds many adjacent interpolations.
                        self.value_end = value_end(self.source, start, quote);
                        if tag.attribute == WxAttribute::Event {
                            part = Part::WxHandler;
                        }
                    }
                    _ => {}
                }
            }
        }
        self.sink.open(part, start);
    }

    fn close(&mut self, end: usize) {
        if let Some(tag) = &mut self.tag {
            tag.depth -= 1;
            if tag.depth == 0 {
                let tag = self.tag.take().unwrap();
                if self.language == Vue && tag.section() && !tag.closing {
                    self.sink.close(end);
                }
                self.sink.close(end);
                self.leave_tag(tag, end);
                return;
            }
        }
        self.sink.close(end);
    }

    fn token(&mut self, token: Token<'s>, range: Range<usize>) {
        let fragment = token.into();
        let Some(tag) = &mut self.tag else {
            self.sink.token(Part::Html(fragment), range);
            return;
        };
        let event = tag.attribute == WxAttribute::Event;
        let part = match token {
            Token::TagBegin if self.language == Vue && tag.vue_edges() => Part::TagEdge(true),
            Token::TagEnd => {
                tag.body = !tag.closing && range.len() == 1;
                if self.language == Vue && tag.vue_edges() {
                    Part::TagEdge(false)
                } else {
                    Part::Html(fragment)
                }
            }
            Token::TagName => {
                if self.language == Wxml || tag.vue_edges() {
                    self.sink.token(Part::TagName(tag.name), range.clone());
                } else {
                    self.sink.token(Part::Html(fragment), range.clone());
                }
                if self.language == Vue {
                    if component(tag.name) {
                        self.sink.token(Part::Component, range);
                    } else if !tag.closing && tag.section() {
                        self.sink.open(Part::SectionAttributes, range.end);
                    }
                } else if matches!(
                    tag.name,
                    "template" | "wxs" | "slot" | "block" | "include" | "import"
                ) {
                    self.sink.token(Part::WxKeyword, range);
                }
                return;
            }
            Token::AttributeName if tag.attribute == WxAttribute::Id => Part::WxId,
            Token::Value if tag.attribute == WxAttribute::Id => Part::WxIdText,
            Token::AttributeName if tag.attribute != WxAttribute::Plain => {
                self.sink.token(Part::Html(fragment), range.clone());
                if tag.attribute == WxAttribute::Special {
                    Part::WxSpecial
                } else {
                    Part::WxDirective
                }
            }
            Token::Equals if event || tag.attribute == WxAttribute::Id => Part::Equals,
            Token::QuoteBegin if event => Part::Quote(true),
            Token::QuoteEnd if event => Part::Quote(false),
            Token::Value if event => Part::WxHandlerText,
            _ => Part::Html(fragment),
        };
        self.sink.token(part, range);
    }
}

fn value_end(source: &str, start: usize, quote: u8) -> usize {
    let bytes = source.as_bytes();
    if quote != 0 {
        let at = start + 1;
        return memchr(quote, &bytes[at..]).map_or(bytes.len(), |n| at + n);
    }
    let mut end = start;
    while let Some(&byte) = bytes.get(end) {
        if byte.is_ascii_whitespace()
            || matches!(byte, b'<' | b'>' | b'\'' | b'"')
            || bytes[end..].starts_with(b"/>")
        {
            break;
        }
        end += 1;
    }
    end
}
