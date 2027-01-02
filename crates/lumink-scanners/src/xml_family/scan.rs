//! Move forward through the XML document without balancing the entire tree.
//! Only the current text context and depth matter for syntax highlighting.

mod dtd;
mod literals;

use std::ops::Range;

use memchr::{memchr, memchr2, memchr3, memmem};
use swc_next_simd::memchr::AsciiByteSet;

use super::{Literal, Name, Part, XmlFamily};
use crate::{ascii, markup, projection::Sink};

pub(super) fn scan<'s>(lang: XmlFamily, source: &'s str, sink: &mut impl Sink<Part<'s>>) {
    let mut scanner = Scanner {
        lang,
        source,
        bytes: source.as_bytes(),
        at: source.len() - source.trim_start_matches('\u{feff}').len(),
        sink,
    };
    scanner.document();
}

#[derive(Clone, Copy)]
struct Body<'s> {
    tag: &'s str,
    media_type: Option<&'s str>,
}

struct Scanner<'s, 'out, S> {
    lang: XmlFamily,
    source: &'s str,
    bytes: &'s [u8],
    at: usize,
    sink: &'out mut S,
}

impl<'s, S: Sink<Part<'s>>> Scanner<'s, '_, S> {
    fn document(&mut self) {
        let mut depth = 0usize;
        let mut body = None;
        while self.at < self.bytes.len() {
            let start = self.at;
            match self.bytes[self.at] {
                b'&' => self.reference(false),
                b'<' if self.starts(b"<!--") => self.comment(),
                b'<' if self.starts(b"<![CDATA[") => self.cdata(body),
                b'<' if self.starts(b"<?") => self.instruction(),
                b'<' if self.starts(b"<!DOCTYPE") => self.doctype(),
                b'<' => body = self.tag(&mut depth),
                _ => {
                    let rest = &self.bytes[self.at..];
                    self.at += memchr2(b'<', b'&', rest).unwrap_or(rest.len());
                    let text = start..self.at;
                    if depth > 0 || !self.source[text.clone()].trim().is_empty() {
                        self.content(body, text, Part::Text);
                    }
                }
            }
            debug_assert!(self.at > start);
        }
    }

    fn starts(&self, pattern: &[u8]) -> bool {
        self.bytes[self.at..].starts_with(pattern)
    }

    fn byte(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn after_spaces(&self, mut pos: usize) -> usize {
        while matches!(self.bytes.get(pos), Some(b' ' | b'\r' | b'\n' | b'\t')) {
            pos += 1;
        }
        pos
    }

    fn spaces(&mut self) {
        self.at = self.after_spaces(self.at);
    }

    fn emit(&mut self, part: Part<'s>, end: usize) {
        self.sink.token(part, self.at..end);
        self.at = end;
    }

    fn take(&mut self, part: Part<'s>, len: usize) {
        self.emit(part, self.at + len);
    }

    fn recover(&mut self) {
        self.emit(Part::Error, ascii::next_char(self.source, self.at));
    }

    fn tag(&mut self, depth: &mut usize) -> Option<Body<'s>> {
        let closing = self.starts(b"</");
        let start = self.at + if closing { 2 } else { 1 };
        let end = name_end(self.source, start);
        if start == end {
            self.emit(Part::Error, start);
            return None;
        }
        let name = &self.source[start..end];
        let template =
            S::SCOPES && self.lang == XmlFamily::Xslt && !closing && name == "xsl:template";
        let empty = S::SCOPES
            && !closing
            && !template
            && self.lang != XmlFamily::Xhtml
            && self.empty_pair(end, name);
        let (scope, role) = if empty {
            (Part::EmptyPair, Name::EmptyPair)
        } else if template {
            (Part::Template, Name::Element)
        } else {
            (Part::Tag(name, closing), Name::Element)
        };
        self.sink.open_scope(scope, self.at);
        self.emit(Part::TagBegin, start);
        self.qualified(role, end);
        let mut body = None;
        let mut media_type = None;
        loop {
            self.spaces();
            match self.byte() {
                None | Some(b'<') => break,
                Some(b'/') if self.starts(b"/>") => {
                    self.take(Part::TagEnd, 2);
                    break;
                }
                Some(b'>') => {
                    self.take(Part::TagEnd, 1);
                    if closing {
                        *depth = depth.saturating_sub(1);
                    } else if empty {
                        self.take(Part::TagBegin, 2);
                        self.qualified(Name::EmptyPair, self.at + name.len());
                        self.take(Part::TagEnd, 1);
                    } else {
                        *depth += 1;
                        body = self.embedded(name, media_type);
                    }
                    break;
                }
                Some(_) => {
                    let end = name_end(self.source, self.at);
                    if closing && end > self.at {
                        self.emit(Part::Error, end);
                    } else if self.at == end {
                        self.recover();
                    } else {
                        let attr = &self.source[self.at..end];
                        let value = self.attribute(attr, end);
                        if attr == "type" {
                            media_type = value;
                        }
                    }
                }
            }
        }
        self.sink.close_scope(self.at);
        body
    }

    // The XML TextMate grammar groups adjacent paired tags on one line.
    // Stop at another opener even if the current tag is malformed.
    fn empty_pair(&self, end: usize, name: &str) -> bool {
        let rest = &self.bytes[end..];
        let Some(pos) = memchr3(b'<', b'>', b'\n', rest) else {
            return false;
        };
        rest[pos..]
            .strip_prefix(b"></")
            .and_then(|tail| tail.strip_prefix(name.as_bytes()))
            .is_some_and(|tail| tail.first() == Some(&b'>'))
            && !rest[..pos].ends_with(b"/")
            && memchr(b'\r', &rest[..pos]).is_none()
    }

    fn qualified(&mut self, role: Name, end: usize) {
        let start = self.at;
        if !S::SCOPES || self.lang == XmlFamily::Xhtml {
            self.emit(Part::Name(role), end);
            return;
        }
        self.at = end;
        if role == Name::EmptyPair {
            self.sink.token(Part::Name(role), start..end);
        }
        let mut local = start;
        if let Some(colon) = memchr(b':', &self.bytes[start..end]) {
            self.sink.token(Part::Prefix(role), start..start + colon);
            local += colon + 1;
            self.sink.token(Part::Colon(role), local - 1..local);
        }
        self.sink.token(Part::Local(role), local..end);
    }

    fn attribute(&mut self, name: &'s str, end: usize) -> Option<&'s str> {
        let eq = self.after_spaces(end);
        if self.bytes.get(eq) != Some(&b'=') {
            self.emit(Part::Error, end);
            self.at = eq;
            return None;
        }
        if self.lang == XmlFamily::Xhtml {
            self.sink.open_scope(Part::Attribute(name), self.at);
        }
        self.qualified(Name::Attribute, end);
        self.at = eq;
        self.take(Part::Equals, 1);
        self.spaces();
        let value = if matches!(self.byte(), Some(b'\'' | b'"')) {
            Some(self.literal(Literal::Attribute, self.bytes.len()))
        } else {
            None
        };
        if self.lang == XmlFamily::Xhtml {
            self.sink.close_scope(self.at);
        }
        value
    }

    fn embedded(&self, name: &'s str, media_type: Option<&'s str>) -> Option<Body<'s>> {
        let name = match self.lang {
            XmlFamily::Svg => name.strip_prefix("svg:").unwrap_or(name),
            XmlFamily::Xhtml => name.strip_prefix("xhtml:").unwrap_or(name),
            _ => return None,
        };
        if !matches!(name, "style" | "script") {
            return None;
        }
        // Trim parameters once, before a body can split into many CDATA fragments.
        let media_type = media_type.map(|ty| ty.split(';').next().unwrap_or_default().trim());
        if media_type.is_some_and(|ty| ty.len() > 48) {
            return None;
        }
        Some(Body {
            tag: name,
            media_type,
        })
    }

    fn content(&mut self, body: Option<Body<'s>>, range: Range<usize>, part: Part<'s>) {
        if range.is_empty() {
            return;
        }
        self.sink.token(part, range.clone());
        if let Some(body) = body {
            markup::body(
                self.source,
                body.tag,
                body.media_type,
                range,
                self.sink,
                Part::Embedded,
            );
        }
    }

    fn cdata(&mut self, body: Option<Body<'s>>) {
        let start = self.at;
        let content = start + b"<![CDATA[".len();
        let end = memmem::find(&self.bytes[content..], b"]]>")
            .map_or(self.bytes.len(), |offset| content + offset);
        self.sink.open_scope(Part::Cdata, start);
        self.emit(Part::CdataStart, content);
        if content < end {
            self.sink.token(Part::CdataMark, start..content);
        }
        self.sink.token(Part::Bracket, content - 1..content);
        self.content(body, content..end, Part::Raw);
        self.at = end;
        if end < self.bytes.len() {
            self.take(Part::CdataEnd, 3);
            self.sink.token(Part::Delimiter, end..self.at);
            if content < end {
                self.sink.token(Part::CdataMark, end..self.at);
            }
        }
        self.sink.close_scope(self.at);
    }

    fn comment(&mut self) {
        self.sink.open(Part::Comment, self.at);
        self.take(Part::CommentMark, 4);
        let rest = &self.bytes[self.at..];
        let end = memmem::find(rest, b"-->").unwrap_or(rest.len());
        for offset in memmem::find_iter(&rest[..end], b"--") {
            let start = self.at + offset;
            self.sink.token(Part::BadComment, start..start + 2);
        }
        self.at += end;
        if self.at < self.bytes.len() {
            self.take(Part::CommentMark, 3);
        }
        self.sink.close(self.at);
    }
}

// XML 1.0 (Fifth Edition) productions 4 and 4a permit characters outside
// Unicode identifier classes, including supplementary plane names.
fn unicode_start(ch: char) -> bool {
    matches!(ch,
        '\u{c0}'..='\u{d6}' | '\u{d8}'..='\u{f6}' | '\u{f8}'..='\u{2ff}'
        | '\u{370}'..='\u{37d}' | '\u{37f}'..='\u{1fff}' | '\u{200c}'..='\u{200d}'
        | '\u{2070}'..='\u{218f}' | '\u{2c00}'..='\u{2fef}' | '\u{3001}'..='\u{d7ff}'
        | '\u{f900}'..='\u{fdcf}' | '\u{fdf0}'..='\u{fffd}' | '\u{10000}'..='\u{effff}'
    )
}

#[inline]
fn name_end(source: &str, start: usize) -> usize {
    let Some(&first) = source.as_bytes().get(start) else {
        return start;
    };
    if !first.is_ascii_alphabetic()
        && !matches!(first, b':' | b'_')
        && (first.is_ascii() || !source[start..].starts_with(unicode_start))
    {
        return start;
    }
    token_end(source, start)
}

#[inline]
fn token_end(source: &str, mut pos: usize) -> usize {
    const NAME_BYTES: AsciiByteSet = AsciiByteSet::new(b"_.-:")
        .with_range(b'a', b'z')
        .with_range(b'A', b'Z')
        .with_range(b'0', b'9');
    let bytes = source.as_bytes();
    let mut run = pos;
    loop {
        match bytes.get(pos) {
            Some(&byte) if NAME_BYTES.contains(byte) => {
                pos += 1;
                // Short names often include XML punctuation. Only enter
                // the SIMD word scanner after a full block of name bytes.
                if pos - run >= 16 {
                    pos += ascii::word_len(&bytes[pos..]);
                    run = pos;
                }
            }
            Some(byte) if !byte.is_ascii() => {
                let ch = source[pos..].chars().next().unwrap();
                if !unicode_start(ch)
                    && !matches!(ch, '\u{b7}' | '\u{300}'..='\u{36f}' | '\u{203f}'..='\u{2040}')
                {
                    break;
                }
                pos += ch.len_utf8();
            }
            _ => break,
        }
    }
    pos
}
