use super::*;

impl<S: Sink<Part>> Scanner<'_, '_, S> {
    pub(super) fn comment(&mut self) -> bool {
        let at = self.at;
        let b = self.b;
        let (part, end, open, close) = match self.byte(at + 1) {
            b'/' => {
                if S::SCOPES
                    && self.lang == JavaFamily::Apex
                    && let Some(start) = code::indent_start(b, at)
                {
                    self.sink.token(Part::CommentIndent, start..at);
                }
                (
                    Part::LineComment,
                    at + 2 + ascii::line_end(&b[at + 2..]),
                    2,
                    0,
                )
            }
            b'*' => {
                let end = code::block_comment_end(b, at, false);
                let doc = self.byte(at + 2) == b'*' && self.byte(at + 3) != b'/';
                let close = if end >= at + 4 && b[at..end].ends_with(b"*/") {
                    2
                } else {
                    0
                };
                (Part::BlockComment, end, if doc { 3 } else { 2 }, close)
            }
            _ => return false,
        };
        if open == 3 {
            self.sink.token(Part::Comment, at..end);
            self.sink.token(Part::Documentation, at..end);
        } else {
            self.sink.token(part, at..end);
        }
        self.emit(Part::CommentMarker, at + open);
        if open == 3 {
            self.tags(end - close);
        }
        self.at = end - close;
        if close != 0 {
            self.emit(Part::CommentMarker, end);
        }
        true
    }

    fn tags(&mut self, end: usize) {
        while let Some(offset) = memchr::memchr(b'@', &self.b[self.at..end]) {
            self.at += offset;
            let start = self.at;
            let tag_end = self.name_end(start + 1);
            if tag_end == start + 1 || self.b[start - 1].is_ascii_alphanumeric() {
                self.at = tag_end;
                continue;
            }
            self.emit(Part::Tag, tag_end);
            if &self.src[start..tag_end] == "@param" {
                self.at += ascii::skip_spaces(&self.b[tag_end..end]);
                if self.starts_name(self.at) {
                    self.emit(Part::DocumentedParam, self.name_end(self.at));
                }
            }
        }
    }

    pub(super) fn number(&mut self) {
        let start = self.at;
        let mut end = code::number_end(self.b, start, self.lang == JavaFamily::Java);
        let kind = match &self.b[start..end] {
            [b'0', b'x' | b'X', ..] => Numeric::Hex,
            [b'0', b'b' | b'B', ..] => Numeric::Binary,
            [b'0', rest @ ..]
                if rest.first().is_some_and(u8::is_ascii_digit)
                    && rest.iter().all(|ch| matches!(ch, b'0'..=b'7' | b'_')) =>
            {
                Numeric::Octal
            }
            _ => Numeric::Decimal,
        };
        if self.byte(end) == b'.'
            && self.lang == JavaFamily::Java
            && self.byte(end + 1) != b'.'
            && !self.starts_name(end + 1)
            && matches!(kind, Numeric::Decimal)
        {
            end += 1;
        }
        if matches!(self.byte(end), b'd' | b'D' | b'f' | b'F' | b'l' | b'L')
            && !self.starts_name(end + 1)
        {
            end += 1;
        }
        self.emit(Part::Number(kind), end);
    }

    pub(super) fn string(&mut self) {
        let start = self.at;
        let quote = self.b[start];
        let triple = match self.lang {
            JavaFamily::Java => self.b[start..].starts_with(b"\"\"\""),
            JavaFamily::Apex => self.b[start..].starts_with(b"'''"),
        };
        let part = if triple {
            Part::TextBlock
        } else if quote == b'\'' {
            Part::Character
        } else {
            Part::String
        };
        let width = if triple { 3 } else { 1 };
        self.sink.open(part, start);
        self.emit(Part::QuoteOpen, start + width);
        // Search each literal once. Only ordinary strings stop at line
        // endings. An escape can hide a candidate closing delimiter.
        let end = self.b.len();
        while self.at < end {
            let rest = &self.b[self.at..];
            let found = if triple {
                memchr::memchr2(quote, b'\\', rest)
            } else {
                swc_next_simd::memchr::memchr4(quote, b'\\', b'\n', b'\r', rest)
            };
            let Some(delta) = found else {
                self.at = end;
                break;
            };
            self.at += delta;
            if matches!(self.b[self.at], b'\r' | b'\n') {
                break;
            }
            if self.b[self.at] == b'\\' {
                if !triple && matches!(self.byte(self.at + 1), b'\r' | b'\n') {
                    self.at += 1;
                    break;
                }
                let mut tail = code::escaped_end(self.src, self.at);
                if self.lang == JavaFamily::Java && matches!(self.byte(self.at + 1), b'0'..=b'7') {
                    let max = if self.byte(self.at + 1) <= b'3' { 2 } else { 1 };
                    tail += self.b[tail..end]
                        .iter()
                        .take(max)
                        .take_while(|b| matches!(b, b'0'..=b'7'))
                        .count();
                }
                self.emit(
                    if quote == b'\'' {
                        Part::CharacterEscape
                    } else {
                        Part::Escape
                    },
                    tail,
                );
            } else if !triple || self.b[self.at..].starts_with(&self.b[start..start + width]) {
                self.emit(Part::QuoteClose, self.at + width);
                break;
            } else {
                self.at += 1;
            }
        }
        self.sink.close(self.at);
    }
}
