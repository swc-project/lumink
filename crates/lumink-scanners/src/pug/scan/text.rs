use super::{Line, Part, Scanner, arguments::Stop};
use crate::{ascii, code, markup, projection::Sink};

const MAX_INLINE: usize = 32;

impl<'s, S: Sink<Part<'s>>> Scanner<'s, '_, S> {
    pub(super) fn tags(&mut self, mut line: Line, mut at: usize) -> usize {
        while at < line.end {
            let (tail, name) = self.head(at, line.end, self.bytes.len());
            line.advance(self.bytes, tail);
            let rest = &self.bytes[tail..line.end];
            match rest {
                [b':', ..] => {
                    self.out.token(Part::Delimiter, tail..tail + 1);
                    at = self.spaces(tail + 1);
                }
                [b'.', ..] if self.spaces(tail + 1) == line.end => {
                    return self.dotted(line, name, tail);
                }
                [b'=', ..] | [b'!', b'=', ..] => {
                    self.output(tail, line.end);
                    break;
                }
                _ => {
                    self.text(tail, line.end, 0);
                    break;
                }
            }
        }
        line.end
    }

    fn dotted(&mut self, line: Line, name: &str, dot: usize) -> usize {
        let body = line.children(self.bytes);
        let end = if body.is_empty() { line.end } else { body.end };
        match name {
            "script" | "style" => {
                self.out.token(Part::Raw, dot..end);
                if name == "style" {
                    markup::style(self.source, body, self.out, Part::Embedded);
                } else {
                    self.js(body);
                }
            }
            _ => {
                self.out.token(Part::Dot, dot..dot + 1);
                self.out.token(Part::Text, body.clone());
                let mut start = body.start;
                while start < end {
                    let last = start + ascii::line_end(&self.bytes[start..end]);
                    self.text(start, last, 0);
                    start = super::next_line(self.bytes, last);
                }
            }
        }
        end
    }

    /// Read only the tag head. A colon followed by a space introduces
    /// another head, whereas a colon within a name belongs to its namespace.
    fn head(&mut self, start: usize, line_end: usize, limit: usize) -> (usize, &'s str) {
        let source = &self.source[..limit];
        let bytes = source.as_bytes();
        let mut name = "";
        let mut at = start;
        if bytes[at] == b'+' {
            at = self.mixin(at, limit, false);
        } else if bytes[at..].starts_with(b"#{") || bytes[at..].starts_with(b"!{") {
            at = self.interpolation(at, line_end, true);
        } else {
            at = code::ident_end(source, at, b"-");
            while at > start && bytes.get(at) == Some(&b':') {
                let next = code::ident_end(source, at + 1, b"-");
                if next == at + 1 {
                    break;
                }
                at = next;
            }
            name = &source[start..at];
            self.out.token(Part::Tag, start..at);
        }
        while at < limit {
            match bytes[at] {
                b'#' | b'.' => {
                    let end = code::ident_end(source, at + 1, b"-");
                    if end == at + 1 {
                        break;
                    }
                    let part = if bytes[at] == b'#' {
                        Part::Id
                    } else {
                        Part::Class
                    };
                    self.out.token(part, at..end);
                    at = end;
                }
                b'(' if at > start => at = self.attributes(at, limit),
                b'&' if bytes[at..].starts_with(b"&attributes(") => at = self.spread(at, limit),
                _ => break,
            }
        }
        (at, name)
    }

    pub(super) fn output(&mut self, at: usize, end: usize) {
        let stop = at + 1 + usize::from(self.bytes[at] == b'!');
        self.out.token(Part::Code, at..end);
        if self.bytes[at] != b'-' {
            self.out.token(Part::Print, at..stop);
        }
        self.js(stop..end);
    }

    pub(super) fn interpolation(&mut self, at: usize, limit: usize, dynamic_tag: bool) -> usize {
        let braces = self.bytes[at] == b'{';
        let open = if braces { at } else { at + 1 };
        let after = markup::balanced_end(&self.source[..limit], open);
        let width = if braces { 2 } else { 1 };
        let closed =
            after >= at + 2 + width && self.bytes[after - width..after].iter().all(|b| *b == b'}');
        let end = if closed { after - width } else { after };
        if braces {
            // Double braces are an expression injection in Zed's Pug
            // query, but ordinary text in the VS Code grammar.
            self.out.token(Part::Delimiter, at..at + 2);
            markup::expression(self.source, at + 2..end, self.out, Part::TemplateExpr);
            self.out.token(Part::Delimiter, end..after);
        } else {
            if dynamic_tag {
                self.out.token(Part::Tag, at..after);
                self.out.token(Part::ComputedTag, at + 2..end);
            } else {
                self.out.token(Part::Interpolation, at..after);
            }
            self.js(at + 2..end);
        }
        after
    }

    fn inline(&mut self, at: usize, limit: usize, depth: usize) -> usize {
        self.out.open(Part::Inline, at);
        self.out.token(Part::InlineMark, at..at + 2);
        let mut next = at + 2;
        while next < limit {
            let tagged = self.bytes[next] != b'+';
            if tagged {
                self.out.open(Part::InlineTag, next);
            }
            let (tail, _) = self.head(next, limit, limit);
            if tagged {
                self.out.close(tail);
            }
            next = tail;
            if self.bytes.get(next) != Some(&b':') || next == limit {
                break;
            }
            self.out.token(Part::Delimiter, next..next + 1);
            next = self.spaces(next + 1).min(limit);
        }
        if matches!(&self.bytes[next..limit], [b'=', ..] | [b'!', b'=', ..]) {
            let end = self.js_end(next, limit, Stop::Inline);
            self.output(next, end);
            next = end;
        } else {
            next = self.text(next, limit, depth);
        }
        if next < limit {
            self.out.token(Part::InlineMark, next..next + 1);
            next += 1;
        }
        self.out.close(next);
        next
    }

    fn html(&mut self, at: usize, limit: usize, in_html: &mut bool) -> usize {
        let mut end = at + 1;
        while end < limit {
            match self.bytes[end] {
                b'\'' | b'"' => end = code::quoted_end(&self.source[..limit], end),
                b'<' => return end,
                b'>' => {
                    end += 1;
                    if !*in_html {
                        self.out.open(Part::Html, at);
                        *in_html = true;
                    }
                    let mut child = self.out.region(at, Part::Embedded);
                    markup::scan(
                        &self.source[at..end],
                        &mut child,
                        |fragment| fragment,
                        b"",
                        |_, _, _| None,
                    );
                    break;
                }
                _ => end += 1,
            }
        }
        end
    }

    // Inline children share the line cursor. Closing brackets in nested
    // tags, interpolation, attributes and ordinary [bracketed] text cannot
    // terminate an enclosing tag.
    pub(super) fn text(&mut self, mut at: usize, limit: usize, depth: usize) -> usize {
        let bytes = &self.bytes[..limit];
        let mut brackets = 0usize;
        let mut in_html = false;
        while at < limit {
            match bytes[at] {
                b'\\' => at = ascii::next_char(&self.source[..limit], at + 1),
                b'#' if bytes.get(at + 1) == Some(&b'[') && depth < MAX_INLINE => {
                    at = self.inline(at, limit, depth + 1);
                }
                b'#' | b'!' | b'{' if bytes.get(at + 1) == Some(&b'{') => {
                    at = self.interpolation(at, limit, false);
                }
                b'&' => {
                    let mut end = at + 1;
                    if bytes.get(end) == Some(&b'#') {
                        end += 1;
                    }
                    let begin = end;
                    while end < limit && bytes[end].is_ascii_alphanumeric() {
                        end += 1;
                    }
                    if end > begin && bytes.get(end) == Some(&b';') {
                        end += 1;
                        self.out.token(Part::Entity, at..end);
                    }
                    at = end;
                }
                b'<' if bytes
                    .get(at + 1)
                    .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'/') =>
                {
                    at = self.html(at, limit, &mut in_html);
                }
                b'[' if depth != 0 => {
                    brackets += 1;
                    at += 1;
                }
                b']' if depth != 0 => {
                    if brackets == 0 {
                        break;
                    }
                    brackets -= 1;
                    at += 1;
                }
                _ => at += 1,
            }
        }
        if in_html {
            self.out.close(at);
        }
        at
    }
}
