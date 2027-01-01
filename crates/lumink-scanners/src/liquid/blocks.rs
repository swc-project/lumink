use memchr::{memchr, memmem};

use super::scan::{Scanner, skip};
use super::{Block, Part};
use crate::{ascii, markup, projection::Sink, stylesheet};

/// A complete, argument-free tag. A substring such as "endraw" in a string
/// or a longer name must not end a block.
#[derive(Clone, Copy)]
struct Tag<'s> {
    name: &'s str,
    start: usize,
    body: usize,
    word: usize,
    close: usize,
    end: usize,
}

impl<'s> Tag<'s> {
    fn read(source: &'s str, start: usize) -> Option<Self> {
        let b = source.as_bytes();
        if !b[start..].starts_with(b"{%") {
            return None;
        }
        let body = start + 2 + usize::from(b.get(start + 2) == Some(&b'-'));
        let word = skip(b, body);
        let last = word + ascii::word_len(&b[word..]);
        let close = skip(b, last);
        let marker = close + usize::from(b.get(close) == Some(&b'-'));
        b[marker..].starts_with(b"%}").then(|| Tag {
            name: &source[word..last],
            start,
            body,
            word,
            close,
            end: marker + 2,
        })
    }

    fn following(source: &'s str, from: usize) -> impl Iterator<Item = Self> {
        memmem::find_iter(&source.as_bytes()[from..], b"{%")
            .filter_map(move |at| Self::read(source, from + at))
    }
}

impl<'s, S: Sink<Part<'s>>> stylesheet::Host<'s> for Scanner<'s, '_, S> {
    type Token = Part<'s>;
    type Output = S;

    fn output(&mut self) -> &mut S {
        self.sink
    }

    fn wrap(fragment: stylesheet::CssFragment<'s>) -> Part<'s> {
        Part::Html(fragment.into())
    }
}

impl<'s, S: Sink<Part<'s>>> Scanner<'s, '_, S> {
    pub(super) fn template(&mut self, at: usize) -> usize {
        let Some(tag) = Tag::read(self.source, at) else {
            return self.ordinary(at);
        };
        match tag.name {
            "comment" => self.comment(tag),
            "raw" => self.block(tag, Block::Raw, "endraw"),
            "doc" => self.block(tag, Block::Doc, "enddoc"),
            "style" => self.block(tag, Block::Style, "endstyle"),
            "stylesheet" => self.block(tag, Block::Style, "endstylesheet"),
            "javascript" => self.block(tag, Block::Script, "endjavascript"),
            "schema" => self.block(tag, Block::Schema, "endschema"),
            _ => self.ordinary(at),
        }
    }

    fn comment(&mut self, open: Tag<'s>) -> usize {
        const MAX_DEPTH: usize = 32;
        self.sink.open(Part::Comment, open.start);
        let mut depth = 1;
        let mut raw = false;
        for tag in Tag::following(self.source, open.end) {
            // Shopify/liquid, tags/comment.rb skips a complete raw body,
            // including any apparent comment delimiters inside it.
            if raw {
                raw = tag.name != "endraw";
                continue;
            }
            if tag.name == "raw" {
                raw = true;
                continue;
            }
            if tag.name == "comment" {
                depth += 1;
                if depth <= MAX_DEPTH {
                    self.sink.open(Part::Comment, tag.start);
                }
            } else if tag.name == "endcomment" {
                if depth <= MAX_DEPTH {
                    self.sink.close(tag.end);
                }
                depth -= 1;
                if depth == 0 {
                    return tag.end;
                }
            }
        }
        for _ in 0..depth.min(MAX_DEPTH) {
            self.sink.close(self.bytes.len());
        }
        self.bytes.len()
    }

    fn boundary(&mut self, tag: Tag<'s>, block: Block, closing: bool) {
        self.sink
            .token(Part::BlockTag(block, closing), tag.start..tag.end);
        let marker = match block {
            Block::Raw | Block::Doc => Part::BareMarker,
            _ if closing => Part::End,
            _ => Part::Begin,
        };
        self.sink.token(marker, tag.start..tag.body);
        self.sink
            .token(Part::BlockName(block), tag.word..tag.word + tag.name.len());
        self.sink.token(marker, tag.close..tag.end);
    }

    fn block(&mut self, tag: Tag<'s>, block: Block, end_name: &str) -> usize {
        self.sink.open(Part::Section(block), tag.start);
        self.boundary(tag, block, false);
        self.sink.open(Part::Body(block), tag.end);
        let close = if tag.name == "style" {
            self.style(tag.end)
        } else {
            let close = Tag::following(self.source, tag.end).find(|t| t.name == end_name);
            let end = close.map_or(self.bytes.len(), |t| t.start);
            match block {
                Block::Doc => self.documentation(tag.end, end),
                Block::Raw => (),
                Block::Style => markup::style(self.source, tag.end..end, self.sink, Part::Html),
                Block::Script | Block::Schema => {
                    let lang = (block == Block::Schema).then_some("application/json");
                    markup::body(
                        self.source,
                        "script",
                        lang,
                        tag.end..end,
                        self.sink,
                        Part::Html,
                    );
                }
            }
            close
        };
        let end = if let Some(close) = close {
            self.sink.close(close.start);
            self.boundary(close, block, true);
            close.end
        } else {
            self.sink.close(self.bytes.len());
            self.bytes.len()
        };
        self.sink.close(end);
        end
    }

    // Only the style tag renders Liquid. Consume entire objects before
    // looking for the next tag, including any quoted endstyle marker.
    fn style(&mut self, start: usize) -> Option<Tag<'s>> {
        let bytes = self.bytes;
        let boundary = |mut at: usize| {
            while let Some(n) = memchr(b'{', &bytes[at..]) {
                at += n;
                if matches!(bytes.get(at + 1), Some(b'{' | b'%')) {
                    return at;
                }
                at += 1;
            }
            bytes.len()
        };
        let mut close = None;
        stylesheet::embedded(self.source, start, self, boundary, |host, at| {
            Some(match Tag::read(host.source, at) {
                Some(tag) if tag.name == "endstyle" => {
                    close = Some(tag);
                    return None;
                }
                Some(tag) if tag.name == "comment" => host.comment(tag),
                Some(tag) if tag.name == "raw" => host.block(tag, Block::Raw, "endraw"),
                _ => host.ordinary(at),
            })
        });
        close
    }

    fn documentation(&mut self, mut at: usize, end: usize) {
        let b = &self.bytes[..end];
        let mut example = None;
        while at < end {
            let last = at + ascii::line_end(&b[at..]);
            let first = at + ascii::skip_spaces(&b[at..last]);
            if first < last && b[first] == b'@' {
                let after = first + 1 + ascii::word_len(&b[first + 1..last]);
                let name = &self.source[first..after];
                if let Some(start) = example.take() {
                    self.sink.token(Part::Example, start..first);
                }
                let value = after + ascii::skip_spaces(&b[after..last]);
                self.sink.token(Part::Annotation, first..after);
                match name {
                    "@param" => self.doc_parameter(value, last),
                    "@example" => example = Some(value),
                    "@description" | "@prompt" => {
                        self.sink.token(Part::DocDescription, value..last)
                    }
                    _ => (),
                }
            }
            at = last + 1;
        }
        if let Some(start) = example {
            self.sink.token(Part::Example, start..end);
        }
    }

    fn doc_parameter(&mut self, mut at: usize, end: usize) {
        let b = &self.bytes[..end];
        if b.get(at) == Some(&b'{')
            && let Some(n) = memchr(b'}', &b[at..])
        {
            self.sink.token(Part::DocType, at..at + n + 1);
            at += n + 1;
            at += ascii::skip_spaces(&b[at..]);
        }
        let last = b[at..]
            .iter()
            .position(u8::is_ascii_whitespace)
            .map_or(end, |n| at + n);
        self.sink.token(Part::DocParam, at..last);
        let text = last + ascii::skip_spaces(&b[last..]);
        self.sink.token(Part::DocDescription, text..end);
    }
}
