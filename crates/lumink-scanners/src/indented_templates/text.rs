use super::{Haml, Part, Slim, scan::Scanner};
use crate::{ascii, markup, projection::Sink, ruby_expr};
use memchr::{memchr2, memchr3};

impl<'s, S: Sink<Part<'s>>> Scanner<'s, '_, S> {
    pub(super) fn content(&mut self, start: usize, end: usize, indent: usize) -> usize {
        if start == end {
            return end;
        }
        let line = &self.source[start..end];
        if self.language == Haml {
            // "==" is interpolated text in Haml and raw Ruby output in Slim.
            let output = line.strip_prefix(['!', '&']).unwrap_or(line);
            if let Some(body) = output.strip_prefix("==") {
                self.sink.token(Part::Verbatim, start..end);
                self.body(end - body.len(), end, Part::VerbatimBody);
                return end;
            }
            if output.starts_with(['=', '~']) {
                return self.script(start, end, line.len() - output.len() + 1);
            }
        } else if line.starts_with('=') {
            return self.script(start, end, 1 + usize::from(line.starts_with("==")));
        }
        let last = if self.language == Slim {
            self.block_end(indent, end)
        } else {
            end
        };
        self.text(start, last)
    }

    pub(super) fn text(&mut self, start: usize, end: usize) -> usize {
        if let Some(last) = self.pipe_lines(start, end, Part::Text) {
            return last;
        }
        self.body(start, end, Part::Text);
        end
    }

    // Haml marks *every* participating line, including the last, with a
    // space and a pipe. Don't feed the marker to the Ruby operator scanner.
    fn pipe_lines(&mut self, mut at: usize, mut end: usize, role: Part<'s>) -> Option<usize> {
        if self.language != Haml {
            return None;
        }
        let mut last = None;
        loop {
            let line = self.source[at..end].trim_end_matches([' ', '\t']);
            let Some(body) = line.strip_suffix('|').filter(|s| s.ends_with([' ', '\t'])) else {
                return last;
            };
            let mark = at + body.len();
            if matches!(role, Part::Code) {
                self.sink.token(role, at..mark);
                self.ruby(at..mark);
            } else {
                self.body(at, mark, role);
            }
            self.sink.token(Part::Continuation, mark..mark + 1);
            last = Some(end);
            at = self.next_line(end);
            end = self.line_end(at);
        }
    }

    pub(super) fn script(&mut self, start: usize, mut end: usize, width: usize) -> usize {
        let mut code = start + width;
        let mut mark = code;
        if self.language == Slim {
            if self.byte(start) == b'-' {
                code = self.space(code);
                mark = code;
            } else {
                while matches!(self.byte(code), b'<' | b'>' | b'\'') {
                    code += 1;
                }
            }
        }
        self.sink.open(Part::RubyLine, start);
        self.sink.token(Part::CodeMark, start..code);
        self.sink.token(Part::CodeOperator, start..start + width);
        self.sink.token(Part::Whitespace, mark..code);
        if let Some(last) = self.pipe_lines(code, end, Part::Code) {
            self.sink.close(last);
            return last;
        }
        // A comma continues a Ruby invocation onto the next physical line.
        // Slim additionally accepts an explicit backslash continuation.
        let mut line = code;
        loop {
            let trimmed = self.source[line..end].trim_end_matches([' ', '\t']);
            if !trimmed.ends_with(',') && !(self.language == Slim && trimmed.ends_with('\\')) {
                break;
            }
            line = self.next_line(end);
            if line == end {
                break;
            }
            end = self.line_end(line);
        }
        self.sink.token(Part::Code, code..end);
        self.ruby(code..end);
        self.sink.close(end);
        end
    }

    pub(super) fn quoted(&mut self, start: usize, end: usize) -> usize {
        let quote = self.byte(start);
        self.sink.open(Part::Quoted(quote), start);
        self.sink.token(Part::QuoteStart, start..start + 1);
        let mut tail = self.interpolated(start + 1, end, Some(quote));
        if tail < end {
            self.sink.token(Part::QuoteEnd, tail..tail + 1);
            tail += 1;
        }
        self.sink.close(tail);
        tail
    }

    pub(super) fn body(&mut self, start: usize, end: usize, role: Part<'s>) {
        self.sink.token(role, start..end);
        let source = &self.source[start..end];
        if !source.contains('<') {
            self.interpolated(start, end, None);
            return;
        }
        // Keep the HTML attribute's quote open across interpolated Ruby.
        let language = self.language;
        let mut child = self.sink.region(start, std::convert::identity);
        markup::scan(source, &mut child, Part::Markup, b"#\\", |at, _, sink| {
            let tail = &source[at..];
            if tail.starts_with("\\\\") {
                Some(at + 2)
            } else if tail.starts_with("\\#{") {
                sink.token(Part::Escaped, at..at + 3);
                Some(at + 3)
            } else if tail.starts_with("#{") {
                Some(
                    Scanner {
                        language,
                        source,
                        sink,
                    }
                    .interpolation(at, source),
                )
            } else {
                None
            }
        });
    }

    // Only a quote, a backslash or an interpolation can interrupt text.
    // Ruby handles its own quoted braces and nested expression boundaries.
    fn interpolated(&mut self, mut at: usize, end: usize, quote: Option<u8>) -> usize {
        let source = &self.source[..end];
        while at < end {
            let remaining = &source.as_bytes()[at..];
            let next = match quote {
                Some(q) => memchr3(q, b'#', b'\\', remaining),
                None => memchr2(b'#', b'\\', remaining),
            };
            let Some(delta) = next else { break };
            at += delta;
            match self.byte(at) {
                b'\\' => {
                    let tail = ascii::next_char(source, at + 1);
                    if source[at..].starts_with("\\#{") {
                        self.sink.token(Part::Escaped, at..tail + 1);
                        at = tail + 1;
                    } else {
                        at = tail;
                    }
                }
                b'#' if source[at..].starts_with("#{") => at = self.interpolation(at, source),
                b'#' => at += 1,
                _ => return at,
            }
        }
        end
    }

    fn interpolation(&mut self, start: usize, source: &str) -> usize {
        let raw = self.language == Slim && source[start..].starts_with("#{{");
        let end = ruby_expr::balanced_end(source, start + 1);
        let open = start + 2 + usize::from(raw);
        let close = if raw && source[open..end].ends_with("}}") {
            end - 2
        } else if source[open..end].ends_with('}') {
            end - 1
        } else {
            end
        };
        self.sink.token(Part::Interpolation, start..end);
        self.sink.token(Part::InterpolationStart, start..open);
        self.sink.token(Part::Brace, start + 1..open);
        self.ruby(open..close);
        self.sink.token(Part::InterpolationEnd, close..end);
        self.sink.token(Part::Brace, close..end);
        end
    }
}
