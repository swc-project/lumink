use memchr::{memchr, memchr2, memchr3};

use super::{MAX_DEPTH, Operator, Part, Path, Scanner, Sink, scan::Group};
use crate::{ascii, code};

impl<S: Sink<Part>> Scanner<'_, S> {
    pub(super) fn number(&mut self, digits: usize) {
        let mut end = code::number_end(self.bytes, digits, false);
        if matches!(
            self.bytes.get(end),
            Some(b'l' | b'L' | b'f' | b'F' | b'd' | b'D')
        ) {
            end += 1;
        }
        // A leading minus belongs to the integer/float in the Scala query.
        // TextMate keeps the operator separate from the unsigned magnitude.
        self.sink.token(Part::Number, self.cursor..end);
        if self.cursor != digits {
            self.consume(Part::Operator(Operator::Arithmetic), digits);
        }
        self.consume(Part::NumberBody, end);
    }

    // A single quote can also start a Scala 2 symbol or Scala 3 quoted code.
    pub(super) fn single_quote(&mut self) {
        let at = self.cursor;
        let first = at + 1;
        let (escape, end) = if self.bytes.get(first) == Some(&b'\\') {
            let (role, end) = self.escape(first);
            (Some(role), end)
        } else {
            (None, ascii::next_char(self.source, first))
        };
        if self.bytes.get(end) == Some(&b'\'') && !matches!(self.bytes[first], b'\r' | b'\n') {
            self.sink.token(Part::Character, at..end + 1);
            self.consume(Part::CharacterOpen, first);
            if let Some(role) = escape {
                self.sink.token(role, first..end);
            }
            self.cursor = end;
            self.consume(Part::CharacterClose, end + 1);
        } else if self.starts_name(first) {
            self.consume(Part::SymbolOpen, first);
            self.consume(Part::Symbol, self.name_end(first));
        } else {
            self.consume(Part::Staging, first);
        }
    }

    fn escape(&self, at: usize) -> (Part, usize) {
        let body = at + 1;
        match self.bytes.get(body) {
            Some(b'0'..=b'7') => {
                let width = if self.bytes[body] <= b'3' { 3 } else { 2 };
                let n = self.bytes[body..]
                    .iter()
                    .take(width)
                    .take_while(|&&b| matches!(b, b'0'..=b'7'))
                    .count();
                (Part::Escape, body + n)
            }
            Some(b'u') => {
                let end = code::escaped_end(self.source, at);
                if end >= body + 5 && self.bytes[end - 4].is_ascii_hexdigit() {
                    (Part::Escape, end)
                } else {
                    (Part::InvalidEscape, body + 1)
                }
            }
            Some(b'b' | b't' | b'n' | b'f' | b'r' | b'"' | b'\'' | b'\\') => {
                (Part::Escape, body + 1)
            }
            Some(b'\n' | b'\r') | None => (Part::InvalidEscape, body),
            _ => (Part::InvalidEscape, ascii::next_char(self.source, body)),
        }
    }

    pub(super) fn string(&mut self, quote: usize, depth: u8) {
        let prefix = &self.source[self.cursor..quote];
        let interpolated = !prefix.is_empty();
        let triple = self.bytes[quote..].starts_with(b"\"\"\"");
        let width = if triple { 3 } else { 1 };
        let text = Part::Text {
            triple,
            interpolated,
        };

        self.sink.open(Part::String, self.cursor);
        if interpolated {
            self.consume(Part::Interpolator, quote);
        }
        self.sink.open(text, quote);
        self.consume(Part::QuoteOpen, quote + width);
        while self.cursor < self.bytes.len() {
            if triple {
                // Only quotes and possible splices are significant in raw text.
                let rest = &self.bytes[self.cursor..];
                let next = if interpolated {
                    memchr2(b'"', b'$', rest)
                } else {
                    memchr(b'"', rest)
                };
                let Some(n) = next else {
                    self.cursor = self.bytes.len();
                    break;
                };
                self.cursor += n;
            }
            let at = self.cursor;
            match self.bytes[at] {
                b'"' if !triple || self.bytes[at..].starts_with(b"\"\"\"") => {
                    if triple {
                        // In a longer run, the final three quotes close the string.
                        while self.bytes.get(self.cursor + 3) == Some(&b'"') {
                            self.cursor += 1;
                        }
                    }
                    self.consume(Part::QuoteClose, self.cursor + width);
                    break;
                }
                b'\n' | b'\r' => break,
                b'\\' if !triple && prefix != "raw" => {
                    let (role, end) = self.escape(at);
                    if interpolated {
                        self.sink.close(at);
                    }
                    self.consume(role, end);
                    if interpolated {
                        self.sink.open(text, end);
                    }
                }
                b'$' if interpolated && self.bytes.get(at + 1) == Some(&b'$') => {
                    self.sink.close(at);
                    self.consume(
                        if triple {
                            Part::EscapedDollar
                        } else {
                            Part::Escape
                        },
                        at + 2,
                    );
                    self.sink.open(text, self.cursor);
                }
                b'$' if interpolated
                    && depth < MAX_DEPTH
                    && (self.bytes.get(at + 1) == Some(&b'{') || self.starts_name(at + 1)) =>
                {
                    self.sink.close(at);
                    self.splice(depth);
                    self.sink.open(text, self.cursor);
                }
                // No slice or span starts at a continuation byte. A single-line
                // body only stops at ASCII punctuation, a newline or EOF.
                _ => self.cursor += 1,
            }
        }
        self.sink.close(self.cursor);
        self.sink.close(self.cursor);
    }

    fn splice(&mut self, depth: u8) {
        let at = self.cursor;
        let body = at + 1;
        let braced = self.bytes[body] == b'{';
        self.sink.open(Part::Template, at);
        self.sink
            .token(Part::TemplateOpen, at..body + usize::from(braced));
        self.sink.token(Part::Dollar, at..body);
        self.sink.open(Part::Substitution, body);
        self.cursor = body;
        if braced {
            self.consume(Part::BareBracket, body + 1);
            self.sink.open(Part::Embedded, self.cursor);
            self.sequence(Group::Splice, depth + 1);
            self.sink.close(self.cursor);
            if self.cursor < self.bytes.len() {
                self.sink
                    .token(Part::BareBracket, self.cursor..self.cursor + 1);
                self.consume(Part::TemplateClose, self.cursor + 1);
            }
        } else {
            self.cursor = if self.bytes[body] == b'`' {
                self.name_end(body)
            } else {
                code::ident_end(self.source, body, b"")
            };
            if self.bytes[body].is_ascii_uppercase() {
                self.sink.token(Part::TypeName, body..self.cursor);
            } else if &self.source[body..self.cursor] == "this" {
                self.sink.token(Part::InterpolatedThis, body..self.cursor);
            }
        }
        self.sink.close(self.cursor);
        self.sink.close(self.cursor);
    }

    pub(super) fn comment(&mut self) {
        let at = self.cursor;
        if self.bytes[at + 1] == b'*' {
            self.block_comment();
            return;
        }
        let end = at + ascii::line_end(&self.bytes[at..]);
        if self.bytes[at..end].starts_with(b"//>") {
            let using = at + 3 + ascii::skip_spaces(&self.bytes[at + 3..end]);
            if self.bytes[using..end].starts_with(b"using")
                && matches!(self.bytes.get(using + 5), Some(b' ' | b'\t'))
            {
                self.directive(using, end);
                return;
            }
        }
        if S::SCOPES
            && let Some(start) = code::indent_start(self.bytes, at)
        {
            self.sink.token(Part::CommentIndent, start..at);
        }
        self.consume(Part::LineComment, end);
        self.sink.token(Part::CommentMarker, at..at + 2);
    }

    fn block_comment(&mut self) {
        let mut level = 0;
        let documentation = self.bytes[self.cursor..].starts_with(b"/**");
        loop {
            let at = self.cursor;
            if self.bytes[at..].starts_with(b"/*") {
                if level == MAX_DEPTH {
                    self.cursor = code::block_comment_end(self.bytes, at, true);
                } else if level == 0 && self.bytes[at..].starts_with(b"/**/") {
                    self.consume(Part::EmptyComment, at + 4);
                    return;
                } else {
                    let doc = level == 0 && documentation;
                    self.sink.open(
                        Part::BlockComment {
                            nested: level != 0,
                            doc,
                        },
                        at,
                    );
                    level += 1;
                    self.consume(Part::CommentMarker, at + 2 + usize::from(doc));
                }
            } else if self.bytes[at..].starts_with(b"*/") {
                self.consume(Part::CommentMarker, at + 2);
                self.sink.close(self.cursor);
                level -= 1;
                if level == 0 {
                    return;
                }
            } else if self.bytes[at] == b'@' {
                self.doc_tag();
            } else {
                self.cursor += 1;
            }
            let tail = &self.bytes[self.cursor..];
            let next = if documentation && level == 1 {
                memchr3(b'/', b'*', b'@', tail)
            } else {
                memchr2(b'/', b'*', tail)
            };
            let Some(delta) = next else {
                self.cursor = self.bytes.len();
                for _ in 0..level {
                    self.sink.close(self.cursor);
                }
                return;
            };
            self.cursor += delta;
        }
    }

    fn doc_tag(&mut self) {
        let at = self.cursor;
        let end = at + 1 + ascii::word_len(&self.bytes[at + 1..]);
        self.cursor = end;
        let role = match &self.source[at..end] {
            "@param" => Some(Part::DocParameter),
            "@tparam" | "@throws" => Some(Part::DocType),
            "@return" | "@see" | "@note" | "@example" | "@author" | "@since" | "@deprecated" => {
                None
            }
            _ => return,
        };
        self.sink.token(Part::DocTag, at..end);
        if let Some(role) = role {
            let start = end + ascii::skip_spaces(&self.bytes[end..]);
            let name = code::ident_end(self.source, start, b"$");
            self.sink.token(role, start..name);
            self.cursor = name;
        }
    }

    fn directive(&mut self, using: usize, end: usize) {
        let at = self.cursor;
        self.sink.token(Part::Directive, at..end);
        self.sink.token(Part::CommentMarker, at..at + 3);
        self.sink
            .token(Part::PathKeyword(Path::Import), using..using + 5);
        let key = using + 5 + ascii::skip_spaces(&self.bytes[using + 5..end]);
        let body = key
            + self.bytes[key..end]
                .iter()
                .take_while(|b| !b.is_ascii_whitespace())
                .count();
        self.sink.token(Part::DirectiveKey, key..body);
        self.sink.token(Part::DirectiveValue, body..end);
        self.cursor = body;
        while self.cursor < end {
            let start = self.cursor;
            match self.bytes[start] {
                b' ' | b'\t' | b',' => self.cursor += 1,
                b'"' => {
                    let stop = code::quoted_end(self.source, start);
                    self.consume(
                        Part::Text {
                            triple: false,
                            interpolated: false,
                        },
                        stop,
                    );
                    self.sink.token(Part::QuoteOpen, start..start + 1);
                    if stop > start + 1 && self.bytes[stop - 1] == b'"' {
                        self.sink.token(Part::QuoteClose, stop - 1..stop);
                    }
                }
                b'0'..=b'9' => {
                    self.consume(Part::NumberBody, code::number_end(self.bytes, start, false))
                }
                b'.' if self.bytes.get(start + 1).is_some_and(u8::is_ascii_digit) => {
                    self.consume(Part::NumberBody, code::number_end(self.bytes, start, false));
                }
                _ => {
                    let len =
                        memchr3(b' ', b'\t', b',', &self.bytes[start..end]).unwrap_or(end - start);
                    self.consume(
                        Part::Text {
                            triple: false,
                            interpolated: false,
                        },
                        start + len,
                    );
                }
            }
        }
    }
}
