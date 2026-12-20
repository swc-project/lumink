mod arguments;
mod text;

use std::ops::Range;

use super::{Part, Pug};
use crate::{ascii, code, markup, projection::Sink, stylesheet::Stylesheet};

pub(super) fn scan<'s>(_: Pug, source: &'s str, out: &mut impl Sink<Part<'s>>) {
    let mut scanner = Scanner {
        source,
        bytes: source.as_bytes(),
        out,
    };
    let mut start = source.len() - source.trim_start_matches('\u{feff}').len();
    while start < source.len() {
        let line = Line::new(scanner.bytes, start);
        let end = if line.content == line.end {
            line.end
        } else {
            scanner.statement(line)
        };
        debug_assert!(end >= line.end);
        start = next_line(scanner.bytes, end);
    }
}

struct Scanner<'s, 'out, S> {
    source: &'s str,
    bytes: &'s [u8],
    out: &'out mut S,
}

#[derive(Clone, Copy)]
struct Line {
    start: usize,
    content: usize,
    end: usize,
}

fn next_line(bytes: &[u8], end: usize) -> usize {
    if bytes[end..].starts_with(b"\r\n") {
        end + 2
    } else {
        end + usize::from(end < bytes.len())
    }
}

impl Line {
    fn new(bytes: &[u8], start: usize) -> Self {
        let content = start + ascii::skip_spaces(&bytes[start..]);
        Self {
            start,
            content,
            end: content + ascii::line_end(&bytes[content..]),
        }
    }

    // A new line is only needed if a multiline argument list crossed this one.
    // The first line still controls the indentation of any following block.
    fn advance(&mut self, bytes: &[u8], at: usize) {
        if at > self.end {
            self.end = at + ascii::line_end(&bytes[at..]);
        }
    }

    fn children(self, bytes: &[u8]) -> Range<usize> {
        let start = next_line(bytes, self.end);
        let mut at = start;
        let mut end = start;
        while at < bytes.len() {
            let line = Self::new(bytes, at);
            if line.content != line.end {
                if line.content - at <= self.content - self.start {
                    break;
                }
                end = line.end;
            }
            at = next_line(bytes, line.end);
        }
        start..end
    }
}

impl<'s, S: Sink<Part<'s>>> Scanner<'s, '_, S> {
    fn spaces(&self, at: usize) -> usize {
        at + ascii::skip_spaces(&self.bytes[at..])
    }

    fn js(&mut self, range: Range<usize>) {
        if !range.is_empty() {
            markup::expression(self.source, range, self.out, Part::Embedded);
        }
    }

    fn keyword(&mut self, range: Range<usize>) {
        let word = &self.source[range.clone()];
        self.out.token(Part::Keyword, range.clone());
        self.out.token(Part::Clause(word), range);
    }

    fn statement(&mut self, line: Line) -> usize {
        let at = line.content;
        let end = line.end;
        let tail = &self.bytes[at..end];
        if tail.starts_with(b"//") {
            let buffered = !tail.starts_with(b"//-");
            let last = line.children(self.bytes);
            let stop = if last.is_empty() { end } else { last.end };
            self.out
                .token(Part::CommentBlock { buffered }, line.start..stop);
            self.out.token(Part::Comment, at..stop);
            return stop;
        }
        if tail.starts_with(b"<!--") {
            let close = memchr::memmem::find(&self.bytes[at + 4..], b"-->")
                .map_or(self.bytes.len(), |n| at + 4 + n + 3);
            self.out
                .token(Part::CommentBlock { buffered: false }, at..close);
            self.out.token(Part::Comment, at..close);
            let last = close + ascii::line_end(&self.bytes[close..]);
            self.text(close, last, 0);
            return last;
        }
        match tail[0] {
            b'|' => {
                self.out.token(Part::Pipe, at..end);
                self.out.token(Part::Delimiter, at..at + 1);
                self.text(at + 1, end, 0);
                return end;
            }
            b'-' if self.spaces(at + 1) == end => {
                let body = line.children(self.bytes);
                let stop = if body.is_empty() { end } else { body.end };
                self.out.token(Part::Code, line.start..stop);
                self.js(body);
                return stop;
            }
            b'-' | b'=' => {
                self.output(at, end);
                return end;
            }
            b':' => return self.filter(line),
            _ if tail.starts_with(b"!=") => {
                self.output(at, end);
                return end;
            }
            _ if tail.starts_with(b"!!!") => {
                self.out.token(Part::Doctype, at..end);
                return end;
            }
            _ => {}
        }
        let word_end = at + ascii::word_len(tail);
        let word = &self.source[at..word_end];
        if word_end == end || matches!(self.bytes[word_end], b' ' | b'\t' | b':') {
            match word {
                "doctype" => {
                    self.out.token(Part::Doctype, at..end);
                    return end;
                }
                "extends" | "include" | "yield" | "append" | "prepend" | "block" => {
                    self.import(at..word_end, end);
                    return end;
                }
                "if" | "else" | "unless" | "for" | "each" | "while" | "until" | "case" | "when"
                | "default" => return self.control(line, word_end),
                "mixin" => {
                    let mut header = line;
                    let after = self.mixin(at, self.source.len(), true);
                    header.advance(self.bytes, after);
                    return header.end;
                }
                _ => {}
            }
        }
        if matches!(tail, b"script." | b"style.") {
            // The raw-tag rule owns indentation on the opening line too.
            self.out.token(Part::Raw, line.start..at);
        }
        self.tags(line, at)
    }

    fn import(&mut self, word: Range<usize>, end: usize) {
        self.out.token(Part::Import, word.start..end);
        let mut next = self.spaces(word.end);
        let mut modifier = None;
        if &self.source[word.clone()] == "block" {
            let last = next + ascii::word_len(&self.bytes[next..end]);
            if matches!(&self.source[next..last], "append" | "prepend") {
                modifier = Some(next..last);
                next = self.spaces(last);
            }
        }
        self.out.token(
            Part::ImportKeyword,
            word.start..modifier.as_ref().map_or(word.end, |r| r.end),
        );
        self.keyword(word);
        if let Some(range) = modifier {
            self.keyword(range);
        }
        while self.bytes.get(next) == Some(&b':') {
            next = self.filter_header(next, end);
            next = self.spaces(next);
        }
        self.out.token(Part::ImportTarget, next..end);
    }

    fn control(&mut self, line: Line, mut word_end: usize) -> usize {
        let start = line.content;
        let end = line.end;
        let word = &self.source[start..word_end];
        let mut expr = self.spaces(word_end);
        if word == "else"
            && self.bytes[expr..end].starts_with(b"if")
            && (expr + 2 == end || self.bytes[expr + 2].is_ascii_whitespace())
        {
            word_end = expr + 2;
            expr = self.spaces(word_end);
        }
        let each = word == "each";
        self.out.open(Part::Control { each }, start);
        self.out.token(Part::FunctionMarker, start..word_end);
        self.keyword(start..word_end);
        let mut stop = end;
        if matches!(word, "each" | "for") {
            self.iteration(expr, end, each);
        } else {
            let split = if matches!(word, "when" | "default") {
                self.js_end(expr, end, arguments::Stop::Case)
            } else {
                end
            };
            self.out.token(Part::Condition, expr..split);
            self.js(expr..split);
            if split < end {
                self.out.open(Part::CaseTag, split);
                self.out.token(Part::Delimiter, split..split + 1);
                stop = self.tags(line, self.spaces(split + 1));
                self.out.close(stop);
            }
        }
        self.out.close(stop);
        stop
    }

    fn iteration(&mut self, start: usize, end: usize, each: bool) {
        let first = code::ident_end(self.source, start, b"$");
        let mut join = self.spaces(first);
        let second = if self.bytes.get(join) == Some(&b',') {
            let name = self.spaces(join + 1);
            let last = code::ident_end(self.source, name, b"$");
            join = self.spaces(last);
            Some(name..last)
        } else {
            None
        };
        let after = join + ascii::word_len(&self.bytes[join..end]);
        let op = &self.source[join..after];
        if first == start || !matches!(op, "in" | "of") {
            self.out.token(Part::Condition, start..end);
            self.js(start..end);
            return;
        }
        let names_end = second.as_ref().map_or(first, |n| n.end);
        if each {
            self.out.token(Part::Iterator, start..names_end);
            self.out.token(Part::Binding, start..first);
            if let Some(name) = second {
                self.out.token(Part::Binding, name);
            }
            self.out.token(Part::Condition, names_end..end);
        } else {
            self.out.token(Part::Condition, start..end);
            self.js(start..names_end);
        }
        self.out.token(Part::Membership(op), join..after);
        self.keyword(join..after);
        self.js(after..end);
    }

    fn filter_header(&mut self, at: usize, limit: usize) -> usize {
        self.out.token(Part::Delimiter, at..at + 1);
        let name = code::ident_end(self.source, at + 1, b"-").min(limit);
        self.out
            .token(Part::FilterName(&self.source[at + 1..name]), at + 1..name);
        if self.bytes.get(name) == Some(&b'(') && name < limit {
            self.attributes(name, limit)
        } else {
            name
        }
    }

    fn filter(&mut self, mut line: Line) -> usize {
        let start = line.content;
        let name = &self.source[start + 1..code::ident_end(self.source, start + 1, b"-")];
        self.out.open(Part::Filter(name), line.start);
        let header = self.filter_header(start, self.source.len());
        line.advance(self.bytes, header);
        let body = line.children(self.bytes);
        let end = if body.is_empty() { line.end } else { body.end };
        match name {
            "scss" | "sass" | "less" | "stylus" | "css" => {
                let dialect = match name {
                    "scss" => Stylesheet::Scss,
                    "sass" => Stylesheet::Sass,
                    "less" => Stylesheet::Less,
                    "stylus" => Stylesheet::Stylus,
                    _ => Stylesheet::Css,
                };
                markup::stylesheet(dialect, self.source, body, self.out, Part::Embedded);
            }
            "uglify-js" | "javascript" => self.js(body),
            _ => {}
        }
        self.out.close(end);
        end
    }
}
