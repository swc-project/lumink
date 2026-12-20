use super::{Haml, IndentedTemplate, Part, Slim};
use crate::{ascii, code, markup, projection::Sink, ruby_expr, stylesheet::Stylesheet};
use std::ops::Range;

pub(super) struct Scanner<'s, 'out, S> {
    pub(super) language: IndentedTemplate,
    pub(super) source: &'s str,
    pub(super) sink: &'out mut S,
}

pub(super) fn scan<'s>(
    language: IndentedTemplate,
    source: &'s str,
    sink: &mut impl Sink<Part<'s>>,
) {
    let mut scanner = Scanner {
        language,
        source,
        sink,
    };
    let mut start = usize::from(source.starts_with('\u{feff}')) * '\u{feff}'.len_utf8();
    while start < source.len() {
        let head = scanner.space(start);
        let end = scanner.line_end(head);
        let last = if head == end {
            end
        } else {
            scanner.line(start, head, end)
        };
        debug_assert!(last >= end);
        start = scanner.next_line(last);
    }
}

impl<'s, S: Sink<Part<'s>>> Scanner<'s, '_, S> {
    pub(super) fn byte(&self, at: usize) -> u8 {
        self.source.as_bytes().get(at).copied().unwrap_or_default()
    }

    pub(super) fn space(&self, at: usize) -> usize {
        at + ascii::skip_spaces(&self.source.as_bytes()[at..])
    }

    pub(super) fn line_end(&self, at: usize) -> usize {
        at + ascii::line_end(&self.source.as_bytes()[at..])
    }

    pub(super) fn next_line(&self, end: usize) -> usize {
        match self.byte(end) {
            b'\r' if self.byte(end + 1) == b'\n' => end + 2,
            b'\r' | b'\n' => end + 1,
            _ => end,
        }
    }

    // Blank lines do not end a block. Exclude the final newline so the
    // indentation of the next sibling is never part of a comment.
    pub(super) fn block_end(&self, indent: usize, mut end: usize) -> usize {
        let mut start = self.next_line(end);
        while start < self.source.len() {
            let head = self.space(start);
            if matches!(self.byte(head), b'\r' | b'\n') {
                start = self.next_line(head);
            } else {
                if head == self.source.len() || head - start <= indent {
                    break;
                }
                end = self.line_end(head);
                start = self.next_line(end);
            }
        }
        end
    }

    pub(super) fn ruby(&mut self, range: Range<usize>) {
        ruby_expr::scan(self.source, range, self.sink, Part::Ruby);
    }

    fn line(&mut self, start: usize, head: usize, end: usize) -> usize {
        let line = &self.source[head..end];
        let indent = head - start;
        if line.starts_with('/') || (self.language == Haml && line.starts_with("-#")) {
            let html = self.language == Slim && line.starts_with("/!");
            let marker = if html || line.starts_with("-#") { 2 } else { 1 };
            let last = self.block_end(indent, end);
            self.sink.token(Part::Comment { html }, start..last);
            self.sink.token(Part::CommentText, head..last);
            self.sink.token(Part::CommentHeader, head..end);
            self.sink.token(Part::CommentMark, head..head + marker);
            return last;
        }
        match (self.language, self.byte(head)) {
            (Haml, b'!') if line.starts_with("!!!") => {
                self.sink.token(Part::Doctype, head..end);
                self.sink.token(Part::Prolog, head..head + 3);
            }
            (Slim, _)
                if line
                    .strip_prefix("doctype")
                    .is_some_and(|s| s.is_empty() || s.starts_with([' ', '\t'])) =>
            {
                self.sink.token(Part::Doctype, head..end);
            }
            (Haml, b'\\') => self.sink.token(Part::Escaped, head..head + 1),
            (Slim, b'|' | b'\'') => {
                let last = self.block_end(indent, end);
                self.sink.token(Part::Verbatim, head..last);
                self.sink.token(Part::VerbatimMark, head..head + 1);
                self.body(self.space(head + 1), last, Part::VerbatimBody);
                return last;
            }
            (_, b'-') => return self.script(head, end, 1),
            _ => {
                if let Some(name) = self.filter_name(head) {
                    let last = self.block_end(indent, end);
                    self.filter(start, head, end, last, name);
                    return last;
                }
                if self.is_tag(head) {
                    return self.tag(start, head, end);
                }
                return self.content(head, end, indent);
            }
        }
        end
    }

    fn filter_name(&self, head: usize) -> Option<&'s str> {
        if self.language == Haml && self.byte(head) != b':' {
            return None;
        }
        let at = head + usize::from(self.language == Haml);
        let end = code::ident_end(self.source, at, b"-");
        let name = &self.source[at..end];
        match self.language {
            Haml if !name.is_empty() => Some(name),
            // A colon after an arbitrary tag in Slim expands an inline child.
            Slim if self.byte(end) == b':'
                && matches!(
                    name,
                    "ruby"
                        | "css"
                        | "scss"
                        | "sass"
                        | "less"
                        | "javascript"
                        | "coffee"
                        | "markdown"
                        | "erb"
                        | "textile"
                        | "rdoc"
                        | "plain"
                ) =>
            {
                Some(name)
            }
            _ => None,
        }
    }

    fn filter(&mut self, start: usize, head: usize, end: usize, last: usize, name: &'s str) {
        let tail = head + name.len() + 1;
        self.sink.token(Part::Filter(name), start..last);
        self.sink.token(Part::FilterHeader(name), head..tail);
        if self.language == Haml {
            self.sink.token(Part::FilterColon, head..head + 1);
            self.sink.token(Part::FilterName(name), head + 1..tail);
        } else {
            self.sink.token(Part::FilterName(name), head..tail - 1);
            self.sink.token(Part::FilterColon, tail - 1..tail);
        }
        let body = if tail < end {
            self.space(tail)
        } else {
            self.next_line(end)
        };
        if body >= last {
            return;
        }
        match name {
            "ruby" => self.ruby(body..last),
            "javascript" => markup::expression(self.source, body..last, self.sink, Part::Markup),
            "css" | "sass" | "scss" | "less" => {
                let style = match name {
                    "sass" => Stylesheet::Sass,
                    "scss" => Stylesheet::Scss,
                    "less" => Stylesheet::Less,
                    _ => Stylesheet::Css,
                };
                markup::stylesheet(style, self.source, body..last, self.sink, Part::Markup);
            }
            _ => self.body(body, last, Part::Text),
        }
    }

    fn is_tag(&self, at: usize) -> bool {
        match (self.language, self.byte(at)) {
            (_, b'.' | b'#') | (Haml, b'%') => code::ident_end(self.source, at + 1, b"-") > at + 1,
            (Slim, b'*') => true,
            (Slim, _) => code::ident_end(self.source, at, b"") > at,
            _ => false,
        }
    }

    // Inline tag expansion in Slim does not increase the Rust call depth.
    fn tag(&mut self, start: usize, mut at: usize, mut end: usize) -> usize {
        let indent = at - start;
        if self.language == Slim {
            self.sink.open(Part::TagLine, start);
        }
        loop {
            at = self.tag_head(at);
            at = self.attributes(at, &mut end, indent);
            if self.language == Slim && self.byte(at) == b':' {
                self.sink.token(Part::Expand, at..at + 1);
                at = self.space(at + 1);
                if self.is_tag(at) {
                    continue;
                }
            }
            // Haml requires the code marker to touch the tag.
            if self.language == Haml && matches!(self.byte(at), b' ' | b'\t') {
                end = self.text(self.space(at), end);
            } else if self.byte(at) == b'/' && self.space(at + 1) == end {
                self.sink.token(Part::Slash, at..at + 1);
            } else {
                end = self.content(at, end, indent);
            }
            break;
        }
        if self.language == Slim {
            self.sink.close(end);
        }
        end
    }

    fn tag_head(&mut self, mut at: usize) -> usize {
        if self.byte(at) == b'%' {
            let end = code::ident_end(self.source, at + 1, b"-:");
            self.sink.token(Part::Tag, at..end);
            self.sink.token(Part::Percent, at..at + 1);
            self.sink.token(Part::TagName, at + 1..end);
            at = end;
        } else if self.language == Slim && !matches!(self.byte(at), b'#' | b'.' | b'*') {
            let end = code::ident_end(self.source, at, b"-:");
            let end = at + self.source[at..end].trim_end_matches(':').len();
            self.sink.token(Part::Tag, at..end);
            at = end;
        }
        while matches!(self.byte(at), b'.' | b'#') {
            let mark = self.byte(at);
            let mut end = code::ident_end(self.source, at + 1, b"-:@");
            if self.language == Slim {
                // Slim permits fractional utility classes such as .w-1/2.
                while self.byte(end) == b'/' && self.byte(end + 1).is_ascii_digit() {
                    end = code::ident_end(self.source, end + 1, b"-:");
                }
                end = at + self.source[at..end].trim_end_matches(':').len();
            }
            if end == at + 1 {
                break;
            }
            let part = if mark == b'.' { Part::Class } else { Part::Id };
            self.sink.token(part, at..end);
            if self.language == Slim {
                self.sink.token(Part::SelectorMark(mark), at..at + 1);
                self.sink.token(Part::SelectorName(mark), at + 1..end);
            }
            at = end;
        }
        at
    }
}
