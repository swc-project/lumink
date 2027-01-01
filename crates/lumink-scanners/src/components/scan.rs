use std::ops::Range;

use memchr::{memchr, memchr2};

use super::{Component, Part, Token, directives, script};
use crate::{
    ascii, code, html,
    markup::{self, Place},
    projection::Sink,
};

pub(super) fn scan<'s>(lang: Component, source: &'s str, sink: &mut impl Sink<Part<'s>>) {
    let mut template = Template::new(lang, source, sink, 0);
    html::document(source, &mut template);
    if let Some(start) = template.raw_start {
        template.sink.token(Part::Raw, start..source.len());
    }
}

struct Template<'s, 'out, S> {
    lang: Component,
    source: &'s str,
    sink: &'out mut S,
    tag: &'s str,
    level: u8,
    unquoted: bool,
    raw_attribute: bool,
    raw_start: Option<usize>,
    bindings: markup::Bindings,
}

// Intercept just the tag and attribute names. Keeping HTML in charge of
// their surrounding layers preserves quote, entity and assignment boundaries.
impl<'s, S: Sink<Part<'s>>> Sink<Token<'s>> for Template<'s, '_, S> {
    const SCOPES: bool = S::SCOPES;

    fn open(&mut self, f: Token<'s>, at: usize) {
        match f {
            Token::Tag(name, _) => {
                self.tag = name;
                self.raw_attribute = false;
                self.raw_start = None;
            }
            Token::Quoted(quote) => self.unquoted = quote == 0,
            Token::Attribute("is:raw") if self.lang == Component::Astro => {
                self.raw_attribute = true;
            }
            _ => {}
        }
        self.sink.open(self.part(f), at);
    }

    fn close(&mut self, end: usize) {
        self.sink.close(end);
    }

    fn token(&mut self, f: Token<'s>, range: Range<usize>) {
        match f {
            Token::TagName => return self.name(range),
            Token::AttributeName if self.lang == Component::Svelte => {
                let component = self
                    .tag
                    .as_bytes()
                    .first()
                    .is_some_and(u8::is_ascii_uppercase);
                return directives::attribute(self.source, range, component, f, self.sink);
            }
            Token::Value if self.unquoted => return self.sink.token(Part::Unquoted, range),
            Token::TagEnd
                if self.raw_attribute
                    && range.len() == 1
                    && !void(self.tag)
                    && !self.tag.eq_ignore_ascii_case("script")
                    && !self.tag.eq_ignore_ascii_case("style") =>
            {
                self.raw_start = Some(range.end);
            }
            _ => {}
        }
        self.sink.token(self.part(f), range);
    }
}

impl<'s, 'out, S: Sink<Part<'s>>> Template<'s, 'out, S> {
    fn new(lang: Component, source: &'s str, sink: &'out mut S, level: u8) -> Self {
        Self {
            lang,
            source,
            sink,
            tag: "",
            level,
            unquoted: false,
            raw_attribute: false,
            raw_start: None,
            bindings: markup::Bindings::default(),
        }
    }

    fn part(&self, token: Token<'s>) -> Part<'s> {
        if self.level == 0 {
            Part::Html(token)
        } else {
            Part::Jsx(token)
        }
    }

    fn name(&mut self, range: Range<usize>) {
        let name = self.tag;
        self.sink.token(Part::TagName, range.clone());
        let start = range.start;
        let component = name.as_bytes().first().is_some_and(u8::is_ascii_uppercase);
        if component {
            self.sink.token(Part::ComponentType, range.clone());
        }
        if self.level > 0 {
            self.sink.token(Part::JsxName(component), range);
        } else if self.lang == Component::Svelte && name.starts_with("svelte:") {
            self.sink.token(Part::Builtin, start..start + 6);
            self.sink.token(Part::ComponentDot, start + 6..start + 7);
            self.sink.token(Part::Element, start + 7..range.end);
        } else if self.lang == Component::Svelte && name == "slot" {
            self.sink.token(Part::Builtin, range);
        } else if component || name.contains('.') {
            let mut at = start;
            for item in name.split('.') {
                if at > start {
                    self.sink.token(Part::ComponentDot, at - 1..at);
                }
                self.sink.token(Part::ComponentName, at..at + item.len());
                at += item.len() + 1;
            }
        } else if name.contains('-') {
            self.sink.token(Part::CustomElement, range);
        } else {
            self.sink.token(Part::Element, range);
        }
    }

    fn expression(&mut self, range: Range<usize>) {
        if self.lang == Component::Svelte {
            expression(self.source, range, self.sink);
            return;
        }
        self.sink.token(
            if self.level == 0 {
                Part::Expression
            } else {
                Part::Nested
            },
            range.clone(),
        );
        let source = &self.source[..range.end];
        // Only expressions containing markup need a new template context.
        // Bound re-entry separately from iterative JS delimiter balancing.
        if self.level >= 12 || !source[range.start..].contains('<') {
            tsx(source, range, self.sink);
            return;
        }
        let mut inner = Template::new(Component::Astro, source, self.sink, self.level + 1);
        inner.inline(range.start);
    }

    // TypeScript can resume after a complete element, e.g. rows.map(x =>
    // <li>{x}</li>). Consume each tag using the same HTML scanner. In code
    // position '<' after an identifier is an operator or a type argument.
    fn inline(&mut self, mut start: usize) {
        use markup::Visitor;
        // Count deeper elements for recovery without growing the scope stack.
        const MAX_ELEMENTS: usize = 64;
        let source = self.source;
        let b = source.as_bytes();
        let mut depth = 0usize;
        let mut at = start;
        while at < b.len() {
            if let Some(raw) = self.raw_start.take() {
                at = raw_end(source, at, self.tag);
                self.sink.token(Part::Raw, raw..at);
                continue;
            }
            if depth != 0 {
                let Some(delta) = memchr::memchr2(b'<', b'{', &b[at..]) else {
                    break;
                };
                at += delta;
                if b[at] == b'{' {
                    at = self.inject(at, Place::Text).unwrap();
                    continue;
                }
            } else {
                match b[at] {
                    b'\'' | b'"' | b'`' => {
                        at = markup::quoted_end(source, at);
                        continue;
                    }
                    b'/' if b.get(at + 1) == Some(&b'*') => {
                        at = code::block_comment_end(b, at, false);
                        continue;
                    }
                    b'/' if b.get(at + 1) == Some(&b'/') => {
                        at += ascii::line_end(&b[at..]);
                        continue;
                    }
                    b'<' if inline_start(&source[start..at], b.get(at + 1).copied()) => {
                        tsx(source, start..at, self.sink);
                    }
                    _ => {
                        at += 1;
                        continue;
                    }
                }
            }
            let closing = depth > 0 && b.get(at + 1) == Some(&b'/');
            let fragment = source[at..].starts_with("<>") || source[at..].starts_with("</>");
            if closing {
                depth -= 1;
            }
            let scoped = S::SCOPES && depth < MAX_ELEMENTS;
            if scoped {
                if closing {
                    self.sink.close(at);
                } else {
                    let bare = bare_element(&b[at + 1..]);
                    self.sink.open(Part::JsxElement { bare }, at);
                }
            }
            let end = if fragment {
                let last = at + 1 + usize::from(closing);
                self.sink.token(Part::Jsx(Token::TagBegin), at..last);
                self.sink.token(Part::Jsx(Token::TagEnd), last..last + 1);
                last + 1
            } else {
                self.tag = "";
                html::markup(source, at, self)
            };
            let paired = fragment
                || (!self.tag.is_empty()
                    && !source[at..end].ends_with("/>")
                    && !matches!(self.tag, "script" | "style")
                    && !void(self.tag));
            if !closing && paired {
                depth += 1;
                if scoped {
                    self.sink.open(Part::JsxChildren, end);
                }
            } else if scoped {
                self.sink.close(end);
            }
            start = end;
            at = end;
        }
        if depth == 0 {
            tsx(source, start..b.len(), self.sink);
        } else if S::SCOPES {
            for _ in 0..depth.min(MAX_ELEMENTS) {
                self.sink.close(b.len());
                self.sink.close(b.len());
            }
        }
    }
}

fn bare_element(tail: &[u8]) -> bool {
    let Some(end) = tail
        .iter()
        .position(|b| b.is_ascii_whitespace() || matches!(b, b'<' | b'>' | b'/'))
    else {
        return false;
    };
    tail[end..].trim_ascii_start().starts_with(b">")
}

fn tsx<'s>(source: &'s str, range: Range<usize>, sink: &mut impl Sink<Part<'s>>) {
    markup::body(source, "script", Some("tsx"), range, sink, Part::Inline);
}

fn inline_start(before: &str, next: Option<u8>) -> bool {
    if !next.is_some_and(|ch| ch.is_ascii_alphabetic() || matches!(ch, b'>' | b'_')) {
        return false;
    }
    let prev = before.trim_ascii_end();
    prev.ends_with("=>")
        || matches!(
            prev.as_bytes().last(),
            None | Some(b'(' | b'[' | b',' | b'=' | b'?' | b':' | b'&' | b'|')
        )
}

pub(super) fn void(name: &str) -> bool {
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

impl<'s, S: Sink<Part<'s>>> markup::Visitor<'s> for Template<'s, '_, S> {
    fn triggers(&self) -> &'static [u8] {
        match self.lang {
            Component::Svelte => b"{",
            Component::Astro => b"{<-&`",
        }
    }

    fn next_markup(&self, tail: &[u8]) -> Option<usize> {
        // Svelte's text scope includes entities. Attributes still use HTML boundaries.
        if S::SCOPES && self.lang == Component::Svelte {
            memchr2(b'<', b'{', tail)
        } else {
            html::next_markup(tail, self.triggers())
        }
    }

    fn text(&mut self, range: Range<usize>) {
        if S::SCOPES
            && self.lang == Component::Svelte
            && !range.is_empty()
            && range.start > 0
            && matches!(self.source.as_bytes()[range.start - 1], b'>' | b'}')
            && self.source.as_bytes()[range.clone()]
                .iter()
                .any(|c| !matches!(c, b'\r' | b'\n'))
        {
            self.sink.token(Part::Text, range);
        }
    }

    fn body(&mut self, tag: &'s str, lang: Option<&'s str>, range: Range<usize>) {
        if self.raw_attribute {
            self.sink.token(Part::Raw, range);
            return;
        }
        self.sink.token(Part::Body(tag, lang), range.clone());
        if S::SCOPES && self.lang == Component::Svelte && tag == "script" {
            let mut script = script::Script::new(self.source, self.sink);
            markup::element_body(
                self.source,
                tag,
                lang,
                range,
                &mut script,
                std::convert::identity,
            );
        } else {
            markup::element_body(self.source, tag, lang, range, self.sink, Part::Markup);
        }
    }

    fn inject(&mut self, at: usize, place: Place<'s>) -> Option<usize> {
        let source = self.source;
        let tail = &source[at..];
        if place == Place::Text && self.lang == Component::Astro {
            // Consume raw text before HTML or the braced expression handler
            // can see its first special character.
            if let Some(start) = self.raw_start.take() {
                let end = raw_end(source, at, self.tag);
                self.sink.token(Part::Raw, start..end);
                return (end > at).then_some(end);
            }
            if tail.starts_with("---") && (at == 0 || &source[..at] == "\u{feff}") {
                return self.frontmatter(at);
            }
            if tail.starts_with("<>") || tail.starts_with("</>") {
                let closing = tail.starts_with("</");
                let last = at + 1 + usize::from(closing);
                self.sink.token(Part::Fragment(closing), at..last + 1);
                self.sink.token(Part::TagBegin, at..last);
                self.sink.token(Part::TagEnd, last..last + 1);
                return Some(last + 1);
            }
        }
        match place {
            Place::Tag {
                name: tag @ ("script" | "style"),
                closing: false,
            } if S::SCOPES && self.lang == Component::Svelte => {
                let end = at + tag.len();
                let language = script::language(&source[end..])?;
                self.name(at..end);
                self.sink.close(end);
                self.sink.open(Part::SectionAttributes(tag, language), end);
                return Some(end);
            }
            Place::Tag { .. } => return None,
            // Braces in ordinary Astro quotes are literal.
            Place::Value { quote: Some(_), .. } if self.lang == Component::Astro => return None,
            Place::Value { quote: None, .. }
                if self.lang == Component::Astro && tail.starts_with('`') =>
            {
                return Some(self.literal(at));
            }
            _ => {}
        }
        if !tail.starts_with('{') {
            return None;
        }
        let attribute = matches!(place, Place::Attribute { .. });
        if self.lang == Component::Svelte
            && (place == Place::Text || attribute)
            && let Some(end) = directives::special(source, at, attribute, self.sink)
        {
            return Some(end);
        }
        let end = self.bindings.end(source, at);
        let close = end - usize::from(source.as_bytes()[end - 1] == b'}');
        self.sink.token(
            if self.level > 0 {
                Part::JsxBegin
            } else if attribute {
                Part::Attribute
            } else {
                Part::Begin
            },
            at..at + 1,
        );
        self.expression(at + 1..close);
        if close < end {
            self.sink.token(
                if self.level > 0 {
                    Part::JsxEnd
                } else if attribute {
                    Part::Attribute
                } else {
                    Part::End
                },
                close..end,
            );
        }
        Some(end)
    }
}

impl<'s, S: Sink<Part<'s>>> Template<'s, '_, S> {
    fn frontmatter(&mut self, at: usize) -> Option<usize> {
        let bytes = self.source.as_bytes();
        let first = at + ascii::line_end(&bytes[at..]);
        if self.source[at..first].trim_ascii_end() != "---" {
            return None;
        }
        self.sink.token(Part::Fence, at..at + 3);
        let mut line = first;
        while line < bytes.len() {
            line += 1;
            let end = line + ascii::line_end(&bytes[line..]);
            if self.source[line..end].trim_ascii_end() == "---" {
                break;
            }
            line = end;
        }
        self.sink.token(Part::Frontmatter, first..line);
        markup::ts_statements(self.source, first..line, self.sink, Part::Markup);
        if line < bytes.len() {
            self.sink.token(Part::Fence, line..line + 3);
            line += 3;
        }
        Some(line)
    }

    // Astro also accepts a backtick string without outer braces.
    fn literal(&mut self, start: usize) -> usize {
        let bytes = self.source.as_bytes();
        self.sink.open(Part::TemplateLiteral, start);
        let mut at = start + 1;
        while at < bytes.len() {
            match bytes[at] {
                b'`' => {
                    at += 1;
                    break;
                }
                b'\\' => at = ascii::next_char(self.source, at + 1),
                b'$' if bytes.get(at + 1) == Some(&b'{') => {
                    let end = markup::balanced_end(self.source, at + 1);
                    let close = end - usize::from(bytes[end - 1] == b'}');
                    self.sink.token(Part::TemplateHole, at..end);
                    self.sink.token(Part::TemplateOpen, at..at + 2);
                    self.sink.token(Part::TemplateBody, at + 2..close);
                    tsx(self.source, at + 2..close, self.sink);
                    self.sink.token(Part::TemplateClose, close..end);
                    at = end;
                }
                _ => at += 1,
            }
        }
        self.sink.close(at);
        at
    }
}

fn raw_end(source: &str, mut at: usize, tag: &str) -> usize {
    while let Some(n) = memchr(b'<', &source.as_bytes()[at..]) {
        at += n;
        if let Some(rest) = source[at..]
            .strip_prefix("</")
            .and_then(|s| s.strip_prefix(tag))
            && rest.trim_ascii_start().starts_with('>')
        {
            return at;
        }
        at += 1;
    }
    source.len()
}

pub(super) fn expression<'s>(source: &'s str, range: Range<usize>, sink: &mut impl Sink<Part<'s>>) {
    if !range.is_empty() {
        sink.token(Part::Expression, range.clone());
        let mut script = script::Script::new(source, sink);
        markup::ts_expression(source, range, &mut script, std::convert::identity);
    }
}
