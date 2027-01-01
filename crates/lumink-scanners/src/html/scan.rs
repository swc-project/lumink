use memchr::{memchr, memchr2, memchr3, memmem};

use super::Token;
use crate::{
    ascii,
    markup::{self, Place, Visitor},
};

pub(crate) fn document<'s>(source: &'s str, visitor: &mut impl Visitor<'s>) {
    Scanner::new(source, visitor).content(0, None);
}

/// Scan one HTML construct at a template expression boundary. The caller
/// owns sibling elements and the nesting limit for nested expressions.
#[cfg(feature = "components")]
pub(crate) fn markup<'s>(source: &'s str, at: usize, visitor: &mut impl Visitor<'s>) -> usize {
    debug_assert_eq!(source.as_bytes().get(at), Some(&b'<'));
    Scanner::new(source, visitor).markup(at)
}

struct Scanner<'s, 'out, V> {
    source: &'s str,
    bytes: &'s [u8],
    visitor: &'out mut V,
}

#[derive(Default)]
struct Languages<'s> {
    lang: Option<&'s str>,
    mime: Option<&'s str>,
}

#[derive(Clone, Copy, PartialEq)]
enum Tag {
    Start,
    End,
    EmbeddedEnd,
}

impl<'s, 'out, V: Visitor<'s>> Scanner<'s, 'out, V> {
    fn new(source: &'s str, visitor: &'out mut V) -> Self {
        Self {
            source,
            bytes: source.as_bytes(),
            visitor,
        }
    }

    /// In title and textarea only the matching end tag is markup. Entities
    /// and template expressions remain visible in both modes.
    fn content(&mut self, mut at: usize, until: Option<&str>) -> usize {
        while let Some(delta) = self.visitor.next_markup(&self.bytes[at..]) {
            self.visitor.text(at..at + delta);
            at += delta;
            let ch = self.bytes[at];
            if self.visitor.triggers().contains(&ch)
                && let Some(end) = self.visitor.inject(at, Place::Text)
            {
                at = end;
            } else if ch == b'&' {
                at = self.entity(at, self.bytes.len(), false);
            } else if ch != b'<' {
                at = crate::ascii::next_char(self.source, at);
            } else if let Some(name) = until {
                if self.closes(at, name) {
                    return at;
                }
                at += 1;
            } else {
                at = self.markup(at);
            }
        }
        self.visitor.text(at..self.bytes.len());
        self.bytes.len()
    }

    fn markup(&mut self, start: usize) -> usize {
        let tail = &self.bytes[start..];
        if tail.starts_with(b"<!--") {
            return self.delimited(start, 4, b"-->", true);
        }
        if tail.starts_with(b"<![CDATA[") {
            return self.delimited(start, 9, b"]]>", false);
        }
        if tail
            .get(..9)
            .is_some_and(|s| s.eq_ignore_ascii_case(b"<!doctype"))
            && tail
                .get(9)
                .is_none_or(|b| b.is_ascii_whitespace() || *b == b'>')
        {
            return self.doctype(start);
        }

        let closing = tail.get(1) == Some(&b'/');
        let begin = start + 1 + usize::from(closing);
        if !self.bytes.get(begin).is_some_and(|b| {
            b.is_ascii_alphabetic() || matches!(b, b'_' | b'@' | b':') || !b.is_ascii()
        }) {
            return start + 1;
        }
        let name_end = begin + name_len(&self.bytes[begin..]);
        let name = &self.source[begin..name_end];
        if !closing && is_code(name) {
            return self.embedded(start, name);
        }
        let tag = if closing { Tag::End } else { Tag::Start };
        let (at, open) = self.tag(start, name, tag, &mut Languages::default());
        if !open || closing {
            return at;
        }
        if name.eq_ignore_ascii_case("textarea") || name.eq_ignore_ascii_case("title") {
            return self.content(at, Some(name));
        }
        if name.eq_ignore_ascii_case("iframe")
            || name.eq_ignore_ascii_case("xmp")
            || name.eq_ignore_ascii_case("noembed")
            || name.eq_ignore_ascii_case("noframes")
        {
            return self.raw_end(at, name);
        }
        at
    }

    fn embedded(&mut self, start: usize, name: &'s str) -> usize {
        if V::HTML_BOUNDARIES {
            self.leading_space(start);
        }
        self.visitor.open(Token::Embedded, start);
        let mut languages = Languages::default();
        let (mut at, open) = self.tag(start, name, Tag::Start, &mut languages);
        let mut complete = false;
        if open {
            let end = self.raw_end(at, name);
            self.visitor
                .body(name, languages.lang.or(languages.mime), at..end);
            at = end;
            if end < self.bytes.len() {
                let closing_name = &self.source[end + 2..end + 2 + name.len()];
                (at, complete) = self.tag(end, closing_name, Tag::EmbeddedEnd, &mut languages);
            }
        }
        self.visitor.close(at);
        if V::HTML_BOUNDARIES && complete {
            let end = at + ascii::skip_spaces(&self.bytes[at..]);
            if end > at && matches!(self.bytes.get(end), None | Some(b'\r' | b'\n')) {
                self.visitor.token(Token::EmbeddedTrailing, at..end);
                return end;
            }
        }
        at
    }

    fn leading_space(&mut self, start: usize) {
        let mut at = start;
        while at > 0 && matches!(self.bytes[at - 1], b' ' | b'\t') {
            at -= 1;
        }
        if at < start && (at == 0 || matches!(self.bytes[at - 1], b'\r' | b'\n')) {
            self.visitor.token(Token::EmbeddedLeading, at..start);
        }
    }

    fn closes(&self, at: usize, name: &str) -> bool {
        let Some(tail) = self.bytes[at..].strip_prefix(b"</") else {
            return false;
        };
        tail.get(..name.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(name.as_bytes()))
            && tail
                .get(name.len())
                .is_none_or(|b| b.is_ascii_whitespace() || matches!(b, b'/' | b'>'))
    }

    fn raw_end(&self, mut at: usize, name: &str) -> usize {
        while let Some(delta) = memchr(b'<', &self.bytes[at..]) {
            at += delta;
            if self.closes(at, name) {
                return at;
            }
            at += 1;
        }
        self.bytes.len()
    }

    /// Returns whether a regular '>' was found. Self-closing and incomplete
    /// tags cannot start a raw-text region.
    fn tag(
        &mut self,
        start: usize,
        name: &'s str,
        tag: Tag,
        languages: &mut Languages<'s>,
    ) -> (usize, bool) {
        let closing = tag != Tag::Start;
        let begin = start + 1 + usize::from(closing);
        self.visitor.open(Token::Tag(name, closing), start);
        self.visitor.token(Token::TagBegin, start..begin);
        if V::HTML_BOUNDARIES && tag == Tag::EmbeddedEnd {
            if name.eq_ignore_ascii_case("style") {
                self.visitor.token(Token::StyleEnd, start..start + 1);
            } else if languages.mime.is_none_or(markup::javascript_type) {
                self.visitor.token(Token::ScriptEnd, start..start + 1);
            }
        }
        let mut at = if !self.visitor.triggers().is_empty()
            && let Some(end) = self.visitor.inject(begin, Place::Tag { name, closing })
        {
            end
        } else {
            let end = begin + name.len();
            self.visitor.token(Token::TagName, begin..end);
            end
        };
        let open = loop {
            at = self.spaces(at);
            let tail = &self.bytes[at..];
            let Some(&ch) = tail.first() else { break false };
            if ch == b'>' || tail.starts_with(b"/>") {
                let end = at + 1 + usize::from(ch == b'/');
                self.visitor.token(Token::TagEnd, at..end);
                at = end;
                break ch == b'>';
            }
            // A dialect can replace only the name, leaving HTML in charge
            // of the assignment, or consume the whole bound attribute.
            if !self.visitor.triggers().is_empty()
                && let Some(end) = self.visitor.inject(at, Place::Attribute { tag: name })
            {
                at = self.assignment(name, &self.source[at..end], end, languages);
                continue;
            }
            if ch == b'<' {
                break false;
            }
            let end = at + name_len(tail);
            if end == at {
                at += 1;
                continue;
            }
            let attribute = &self.source[at..end];
            self.visitor.open(Token::Attribute(attribute), at);
            self.visitor.token(Token::AttributeName, at..end);
            at = self.assignment(name, attribute, end, languages);
            self.visitor.close(at);
        };
        self.visitor.close(at);
        (at, open)
    }

    fn assignment(
        &mut self,
        tag: &'s str,
        name: &'s str,
        end: usize,
        languages: &mut Languages<'s>,
    ) -> usize {
        let equal = self.spaces(end);
        if self.bytes.get(equal) != Some(&b'=') {
            return end;
        }
        self.visitor.token(Token::Equals, equal..equal + 1);
        let start = self.spaces(equal + 1);
        let (at, value) = self.value(tag, name, start);
        if name.eq_ignore_ascii_case("lang") {
            languages.lang.get_or_insert(value);
        } else if name.eq_ignore_ascii_case("type") {
            languages.mime.get_or_insert(value);
        }
        at
    }

    fn value(&mut self, tag: &'s str, name: &'s str, start: usize) -> (usize, &'s str) {
        let quote = self
            .bytes
            .get(start)
            .copied()
            .filter(|b| matches!(b, b'\'' | b'"'));
        let inline = if name.eq_ignore_ascii_case("style") {
            Some((Token::InlineStyle, Token::StyleValue))
        } else if name.get(..2).is_some_and(|s| s.eq_ignore_ascii_case("on"))
            && name.len() > 2
            && name.as_bytes()[2..].iter().all(u8::is_ascii_alphabetic)
        {
            Some((Token::InlineScript, Token::ScriptValue))
        } else {
            None
        };
        if let Some((layer, _)) = inline {
            self.visitor.open(layer, start);
        }
        self.visitor
            .open(Token::Quoted(quote.unwrap_or_default()), start);
        let begin = start + usize::from(quote.is_some());
        if quote.is_some() {
            self.visitor.token(Token::QuoteBegin, start..begin);
        }
        let place = Place::Value { tag, name, quote };
        let mut at = begin;
        while at < self.bytes.len() {
            let ch = self.bytes[at];
            if quote == Some(ch) {
                break;
            }
            if self.visitor.value_triggers().contains(&ch)
                && let Some(end) = self.visitor.inject(at, place)
            {
                at = end;
                continue;
            }
            if quote.is_none() && unquoted_end(&self.bytes[at..]) {
                break;
            }
            let text = at;
            at = value_end(self.bytes, at, quote, self.visitor.value_triggers());
            self.visitor.token(Token::Value, text..at);
            if let Some((_, layer)) = inline {
                self.visitor.token(layer, text..at);
            }
            let mut cursor = text;
            while let Some(delta) = memchr(b'&', &self.bytes[cursor..at]) {
                cursor = self.entity(cursor + delta, at, true);
            }
        }
        let value = &self.source[begin..at];
        if quote.is_some() && at < self.bytes.len() {
            self.visitor.token(Token::QuoteEnd, at..at + 1);
            // The inline grammar also wraps the closing quote, inside the
            // punctuation layer. The opening quote remains HTML.
            if let Some((_, layer)) = inline {
                self.visitor.token(layer, at..at + 1);
            }
            at += 1;
        }
        self.visitor.close(at);
        if inline.is_some() {
            self.visitor.close(at);
        }
        (at, value)
    }

    fn spaces(&self, mut at: usize) -> usize {
        while self.bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
        at
    }

    fn entity(&mut self, start: usize, limit: usize, in_attribute: bool) -> usize {
        let begin = start + 1;
        let Some(at) = semicolon(&self.bytes[..limit], start) else {
            return begin;
        };
        let name = &self.source[begin..at];
        self.visitor
            .token(Token::Entity(name, in_attribute), start..at + 1);
        self.visitor.token(Token::EntityMark, start..begin);
        if !name.starts_with('#') {
            self.visitor.token(Token::EntityMark, at..at + 1);
        }
        at + 1
    }

    fn delimited(
        &mut self,
        start: usize,
        prefix: usize,
        terminator: &[u8],
        comment: bool,
    ) -> usize {
        let body = start + prefix;
        let close = memmem::find(&self.bytes[body..], terminator).map(|n| body + n);
        let end = close.map_or(self.bytes.len(), |at| at + terminator.len());
        if comment {
            self.visitor.token(Token::Comment, start..end);
            self.visitor.token(Token::CommentMark, start..body);
            if let Some(at) = close {
                self.visitor.token(Token::CommentMark, at..end);
            }
        } else {
            self.visitor.token(Token::Cdata, start..end);
            self.visitor.token(Token::TagBegin, start..body);
            self.visitor
                .token(Token::CdataBody, body..close.unwrap_or(end));
            if let Some(at) = close {
                self.visitor.token(Token::TagEnd, at..end);
            }
        }
        end
    }

    fn doctype(&mut self, start: usize) -> usize {
        let mut at = start + 9;
        self.visitor.open(Token::Doctype, start);
        self.visitor.token(Token::TagBegin, start..start + 2);
        self.visitor.token(Token::DoctypeName, start + 2..at);
        loop {
            at = self.spaces(at);
            let Some(&ch) = self.bytes.get(at) else { break };
            if ch == b'>' {
                self.visitor.token(Token::TagEnd, at..at + 1);
                at += 1;
                break;
            }
            if ch == b'<' {
                break;
            }
            let word = at;
            if matches!(ch, b'\'' | b'"') {
                at += 1;
                at = memchr(ch, &self.bytes[at..]).map_or(self.bytes.len(), |n| at + n + 1);
                self.visitor.token(Token::DoctypeString, word..at);
            } else {
                while self
                    .bytes
                    .get(at)
                    .is_some_and(|b| !b.is_ascii_whitespace() && !matches!(b, b'<' | b'>'))
                {
                    at += 1;
                }
                self.visitor.token(Token::DoctypeValue, word..at);
            }
        }
        self.visitor.close(at);
        at
    }
}

fn is_code(name: &str) -> bool {
    name.eq_ignore_ascii_case("script") || name.eq_ignore_ascii_case("style")
}

// Delimiters can change while a template is being scanned. Only the lead
// byte of a UTF-8 delimiter can start an injection.
fn lead(b: u8) -> bool {
    !matches!(b, 0x80..=0xbf)
}

pub(crate) fn next_markup(tail: &[u8], triggers: &[u8]) -> Option<usize> {
    match triggers {
        [] => memchr2(b'<', b'&', tail),
        [a] if lead(*a) => memchr3(b'<', b'&', *a, tail),
        _ => tail
            .iter()
            .position(|b| matches!(b, b'<' | b'&') || (lead(*b) && triggers.contains(b))),
    }
}

pub(crate) fn name_len(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|b| {
            b.is_ascii_whitespace() || matches!(b, b'<' | b'>' | b'"' | b'\'' | b'/' | b'=')
        })
        .unwrap_or(bytes.len())
}

fn unquoted_end(bytes: &[u8]) -> bool {
    bytes[0].is_ascii_whitespace()
        || matches!(bytes[0], b'<' | b'>' | b'"' | b'\'')
        || bytes.starts_with(b"/>")
}

// A matched entity must stay within the same value chunk, even if a
// custom template marker could match a byte in the entity's spelling.
fn value_end(bytes: &[u8], start: usize, quote: Option<u8>, triggers: &[u8]) -> usize {
    let simple = |b: u8| lead(b) && !b.is_ascii_alphanumeric() && !matches!(b, b'#' | b';');
    if let Some(q) = quote {
        let tail = &bytes[start + 1..];
        let end = |offset: Option<usize>| offset.map_or(bytes.len(), |n| start + 1 + n);
        match triggers {
            [] => return end(memchr(q, tail)),
            [a] if simple(*a) => return end(memchr2(q, *a, tail)),
            [a, b] if simple(*a) && simple(*b) => return end(memchr3(q, *a, *b, tail)),
            _ => {}
        }
    }
    let mut at = start;
    while let Some(&ch) = bytes.get(at) {
        if at != start
            && (quote == Some(ch)
                || quote.is_none() && unquoted_end(&bytes[at..])
                || lead(ch) && triggers.contains(&ch))
        {
            break;
        }
        if ch == b'&'
            && let Some(end) = semicolon(bytes, at)
        {
            at = end + 1;
        } else {
            at += 1;
        }
    }
    at
}

fn semicolon(bytes: &[u8], start: usize) -> Option<usize> {
    let mut at = start + 1;
    if bytes.get(at) == Some(&b'#') {
        at += 1;
        let hex = matches!(bytes.get(at), Some(b'x' | b'X'));
        at += usize::from(hex);
        let digits = at;
        while bytes.get(at).is_some_and(|b| {
            if hex {
                b.is_ascii_hexdigit()
            } else {
                b.is_ascii_digit()
            }
        }) {
            at += 1;
        }
        if at == digits {
            return None;
        }
    } else {
        if !bytes.get(at).is_some_and(u8::is_ascii_alphabetic) {
            return None;
        }
        while bytes.get(at).is_some_and(u8::is_ascii_alphanumeric) {
            at += 1;
        }
    }
    (bytes.get(at) == Some(&b';')).then_some(at)
}

#[cfg(test)]
mod tests {
    use super::{next_markup, value_end};

    #[test]
    fn template_markers_cannot_start_in_utf8_or_split_an_entity() {
        // Both characters end with BB, but only the second starts a delimiter.
        let text = "aû»";
        let triggers = "»".as_bytes();
        assert_eq!(next_markup(text.as_bytes(), triggers), Some("aû".len()));
        let value = "aû&amp;&#x1f466;»";
        for quote in [None, Some(b'"')] {
            for markers in [triggers, "m;#»".as_bytes()] {
                assert_eq!(
                    value_end(value.as_bytes(), 0, quote, markers),
                    value.find('»').unwrap()
                );
            }
        }
    }
}
