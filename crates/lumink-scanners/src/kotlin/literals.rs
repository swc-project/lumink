use memchr::{memchr, memchr2, memchr3};

use super::{Part, Scanner, Sink};
use crate::{ascii, code};

// Only string expressions recurse. Brackets and nested comments use explicit
// depth counters. Beyond this limit template text stays inside its string.
const MAX_TEMPLATES: usize = 24;

impl<S: Sink<Part>> Scanner<'_, S> {
    pub(super) fn line_comment(&mut self) {
        let start = self.pos;
        self.pos += ascii::line_end(&self.bytes[start..]);
        self.sink.token(Part::LineComment, start..self.pos);
    }

    pub(super) fn block_comment(&mut self) {
        let start = self.pos;
        self.pos = code::block_comment_end(self.bytes, start, true);
        let doc = self.bytes.get(start + 2) == Some(&b'*');
        self.sink.token(Part::BlockComment(doc), start..self.pos);
        if !doc {
            return;
        }

        self.sink.token(Part::Doc, start..self.pos);
        let bytes = &self.bytes[..self.pos];
        let mut at = start + 3;
        while let Some(offset) = memchr(b'@', &bytes[at..]) {
            let tag = at + offset;
            at = tag + 1 + ascii::word_len(&bytes[tag + 1..]);
            let argument = match &self.source[tag + 1..at] {
                "property" | "param" => Some(Part::DocParameter),
                "exception" | "throws" => Some(Part::ClassName),
                "return" | "constructor" | "receiver" | "sample" | "see" | "author" | "since"
                | "suppress" => None,
                _ => continue,
            };
            self.sink.token(Part::DocTag, tag..at);
            if let Some(part) = argument {
                at += ascii::skip_spaces(&bytes[at..]);
                at += usize::from(bytes.get(at) == Some(&b'['));
                let end = code::ident_end(&self.source[..self.pos], at, b".");
                self.sink.token(part, at..end);
                at = end;
            }
        }
    }

    pub(super) fn number(&mut self) {
        let start = self.pos;
        let bytes = self.bytes;
        let end = code::number_end(bytes, start, false);
        let mut part = match bytes.get(start..start + 2) {
            Some(b"0x" | b"0X") => Part::Hex,
            Some(b"0b" | b"0B") => Part::Binary,
            _ if memchr3(b'.', b'e', b'E', &bytes[start..end]).is_some() => Part::Float,
            _ => Part::Integer,
        };
        self.pos = end;
        if matches!(part, Part::Integer | Part::Float)
            && matches!(bytes.get(end), Some(b'f' | b'F'))
        {
            self.pos += 1;
            part = Part::Float;
        } else if !matches!(part, Part::Float) {
            self.pos += usize::from(matches!(bytes.get(end), Some(b'u' | b'U')));
            self.pos += usize::from(bytes.get(self.pos) == Some(&b'L'));
        }
        self.sink.token(part, start..self.pos);
        // Zed captures both the suffixed integer node and its numeric child.
        if self.pos != end && !matches!(part, Part::Float) {
            self.sink.token(Part::Unsuffixed, start..end);
        }
    }

    pub(super) fn character(&mut self) {
        let start = self.pos;
        self.pos = code::quoted_end(self.source, start);
        self.sink.token(Part::Character, start..self.pos);
        if self.bytes.get(start + 1) == Some(&b'\\') {
            let end = code::escaped_end(&self.source[..self.pos], start + 1);
            self.sink.token(Part::CharacterEscape, start + 1..end);
        }
    }

    pub(super) fn string(&mut self, depth: usize, regex: bool) {
        let bytes = self.bytes;
        let start = self.pos;
        // Kotlin multi-dollar strings set the arity at the opening quote.
        // Consume a stray run of dollars in one step even on incomplete input.
        while bytes.get(self.pos) == Some(&b'$') {
            self.pos += 1;
        }
        if bytes.get(self.pos) != Some(&b'"') {
            return;
        }
        let dollars = (self.pos - start).max(1);
        let raw = bytes[self.pos..].starts_with(b"\"\"\"");
        self.pos += if raw { 3 } else { 1 };
        let mut opened = false;
        loop {
            let tail = &bytes[self.pos..];
            if raw {
                // In raw strings backslashes are literal, even before '$'.
                self.pos += memchr2(b'"', b'$', tail).unwrap_or(tail.len());
            } else {
                let stop = memchr3(b'"', b'$', b'\\', tail).unwrap_or(tail.len());
                self.pos += ascii::line_end(&tail[..stop]);
            }
            // Plain strings can be emitted with one known range. Reserve
            // a parent only when a child might be emitted before the end.
            if !opened && matches!(bytes.get(self.pos), Some(b'\\' | b'$')) {
                self.sink.open(Part::String, start);
                if regex {
                    self.sink.open(Part::Regex, start);
                }
                opened = true;
            }
            match bytes.get(self.pos) {
                Some(b'"') if raw => {
                    let quotes = self.pos;
                    while bytes.get(self.pos) == Some(&b'"') {
                        self.pos += 1;
                    }
                    if self.pos - quotes >= 3 {
                        break;
                    }
                }
                Some(b'"') => {
                    self.pos += 1;
                    break;
                }
                Some(b'\\') => {
                    let escape = self.pos;
                    if matches!(bytes.get(escape + 1), Some(b'\r' | b'\n')) {
                        self.pos += 1;
                        break;
                    }
                    self.pos = code::escaped_end(self.source, escape);
                    self.sink.token(Part::Escape, escape..self.pos);
                }
                Some(b'$') => self.substitute(dollars, depth),
                _ => break,
            }
        }
        if !opened {
            self.sink.token(Part::String, start..self.pos);
            if regex || bytes[self.pos..].starts_with(b".toRegex(") {
                self.sink.token(Part::Regex, start..self.pos);
            }
            return;
        }
        if regex {
            self.sink.close(self.pos);
        }
        self.sink.close(self.pos);
    }

    fn substitute(&mut self, dollars: usize, depth: usize) {
        let run = self.pos;
        while self.bytes.get(self.pos) == Some(&b'$') {
            self.pos += 1;
        }
        if self.pos - run < dollars {
            return;
        }
        let start = self.pos - dollars;
        if self.bytes.get(self.pos) == Some(&b'{') && depth < MAX_TEMPLATES {
            self.pos += 1;
            self.sink.open(Part::Expression, start);
            self.sink.token(Part::Begin, start..self.pos);
            while self
                .bytes
                .get(self.pos)
                .is_some_and(u8::is_ascii_whitespace)
            {
                self.pos += 1;
            }
            self.sink.open(Part::Hole, self.pos);
            let last = self.code(depth + 1);
            self.sink.close(last);
            if self.bytes.get(self.pos) == Some(&b'}') {
                self.sink.token(Part::End, self.pos..self.pos + 1);
                self.pos += 1;
            }
            self.sink.close(self.pos);
        } else if self.is_name(self.pos) {
            let end = self.name_end(self.pos);
            self.sink.token(Part::Substitution, start..end);
            self.sink.token(Part::Dollar, start..self.pos);
            self.sink.token(Part::Hole, self.pos..end);
            self.pos = end;
        }
    }
}
