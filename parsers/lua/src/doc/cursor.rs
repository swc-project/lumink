use super::*;

pub(super) fn trim_indent(text: &str) -> &str {
    let mut n = 0;
    while matches!(text.as_bytes().get(n), Some(b' ' | b'\t')) {
        n += 1;
    }
    &text[n..]
}

// Tags and labels use simple identifiers. Unlike type names, they stop
// before punctuation such as a dot or a dash.
pub(super) fn identifier(text: &str) -> (&str, &str) {
    let mut n = 0;
    while let Some(&b) = text.as_bytes().get(n) {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' => n += 1,
            128..=255 => {
                let rest = text[n..].trim_start_matches(|c: char| c.is_alphanumeric() || c == '_');
                return (&text[..text.len() - rest.len()], rest);
            }
            _ => break,
        }
    }
    text.split_at(n)
}

impl<'a> Parser<'a, '_> {
    pub(super) fn emit(&mut self, kind: E, span: Span) {
        if self.reductions || !matches!(kind, E::Type(_)) {
            self.events.push(Event { kind, span });
        }
    }

    pub(super) fn pos(&self) -> u32 {
        self.end - self.rest.len() as u32
    }

    pub(super) fn line(&mut self) {
        let input = trim_indent(self.tail);
        let start = self.limit - input.len() as u32;
        let len = memchr::memchr2(b'\r', b'\n', input.as_bytes()).unwrap_or(input.len());
        let (line, tail) = input.split_at(len);
        self.tail = tail.trim_start_matches(['\r', '\n']);
        self.end = start + len as u32;
        self.rest = trim_indent(line.strip_prefix("---").unwrap_or_default());
        if self.tail.is_empty() && line.starts_with("--") && trim_indent(&line[2..]).is_empty() {
            self.end = start + 2;
        }
        // A prose continuation may have no tokens at all. Its trailing
        // spaces cannot be measured from a token on a preceding line.
        self.last = self.end;
        let prefix = if matches!(self.byte(), b'@' | b'|') {
            self.pos()
        } else {
            self.end
        };
        self.emit(E::Comment { prefix }, (start..self.end).into());
    }

    pub(super) fn continuation(&self) -> Option<&'a str> {
        trim_indent(self.tail).strip_prefix("---").map(trim_indent)
    }

    pub(super) fn more(&mut self) {
        if self.rest.is_empty()
            && self
                .continuation()
                .is_some_and(|s| !s.starts_with(['@', '|']))
        {
            self.line();
        }
    }

    pub(super) fn byte(&self) -> u8 {
        self.rest.as_bytes().first().copied().unwrap_or(0)
    }

    pub(super) fn at(&self, ch: u8) -> bool {
        self.byte() == ch
    }

    pub(super) fn take(&mut self, len: usize) -> Span {
        let start = self.pos();
        self.rest = trim_indent(&self.rest[len..]);
        self.last = start + len as u32;
        (start..self.last).into()
    }

    pub(super) fn token(&mut self, kind: E, len: usize) -> Span {
        let span = self.take(len);
        self.emit(kind, span);
        span
    }

    pub(super) fn eat(&mut self, ch: u8) -> bool {
        if !self.at(ch) {
            return false;
        }
        match ch {
            b'(' | b')' | b'[' | b']' | b'{' | b'}' | b'<' | b'>' => {
                self.token(E::Bracket, 1);
            }
            b':' | b',' | b'?' | b'|' => {
                self.token(E::Delimiter, 1);
            }
            _ => {
                self.take(1);
            }
        }
        true
    }

    pub(super) fn dots(&mut self) -> bool {
        if !self.rest.starts_with("...") {
            return false;
        }
        self.take(3);
        true
    }

    pub(super) fn word(&self) -> &'a str {
        let bytes = self.rest.as_bytes();
        if !matches!(self.byte(), b'a'..=b'z' | b'A'..=b'Z' | b'_' | 128..=255) {
            return "";
        }
        let mut n = 1;
        while let Some(&b) = bytes.get(n) {
            match b {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | 128..=255 => {}
                b'.' | b'-' | b'*' if !matches!(bytes.get(n + 1), Some(b'.' | b'-' | b'*')) => {}
                _ => break,
            }
            n += 1;
        }
        &self.rest[..n]
    }

    pub(super) fn name(&mut self, role: N) -> Option<Span> {
        let word = self.word();
        (!word.is_empty()).then(|| self.token(E::Name(role), word.len()))
    }

    pub(super) fn quoted(&mut self, kind: E) -> Span {
        let span = self.take_quoted();
        self.emit(kind, span);
        span
    }

    pub(super) fn take_quoted(&mut self) -> Span {
        let quote = self.byte();
        let mut escaped = false;
        for (i, &byte) in self.rest.as_bytes().iter().enumerate().skip(1) {
            if !escaped && byte == quote {
                return self.take(i + 1);
            }
            escaped = !escaped && byte == b'\\';
        }
        self.take(self.rest.len())
    }

    pub(super) fn describe(&mut self) {
        if !self.long && !self.rest.is_empty() {
            self.token(E::Description, self.rest.len());
        }
    }
}
