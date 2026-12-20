//! Dockerfile values and arrays. A leading '[' may also be the shell test
//! command, so check for a complete string-array shape before suppressing it.

use std::ops::Range;

use memchr::{memchr2, memchr3};

use super::{
    Part,
    scan::{Scanner, comment},
};
use crate::{ascii, projection::Sink};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Mode {
    Docker,
    User,
    Image,
    Exec,
    Paths,
    Opaque,
}

pub(super) fn continuation(b: &[u8], at: usize, escape: u8) -> Option<usize> {
    if b.get(at) != Some(&escape) {
        return None;
    }
    let nl = at + 1 + ascii::skip_spaces(&b[at + 1..]);
    match &b[nl..] {
        [b'\r', b'\n', ..] => Some(nl + 2),
        [b'\r' | b'\n', ..] => Some(nl + 1),
        _ => None,
    }
}

pub(super) fn gap(
    b: &[u8],
    mut at: usize,
    escape: u8,
    mut comment: impl FnMut(usize, usize, usize),
) -> usize {
    let mut joined = false;
    while at < b.len() {
        let start = at;
        at += ascii::skip_spaces(&b[at..]);
        if let Some(next) = continuation(b, at, escape) {
            at = next;
        } else if joined && b.get(at) == Some(&b'#') {
            let end = at + ascii::line_end(&b[at..]);
            comment(start, at, end);
            at = end;
        } else if matches!(b.get(at), Some(b'\r' | b'\n' | b'\x0c')) {
            at += 1;
        } else {
            break;
        }
        joined = true;
    }
    at
}

impl<'s, S: Sink<Part>> Scanner<'s, '_, S> {
    pub(super) fn skip(&mut self, at: usize, end: usize) -> usize {
        gap(&self.text.as_bytes()[..end], at, self.escape, |a, b, c| {
            comment(self.sink, a, b, c);
        })
    }

    /// Return the command path, or an empty string on a partial array.
    /// A test such as [ "$USER" = root ] must stay in the shell scanner.
    pub(super) fn exec_form(&self, at: usize, end: usize) -> Option<&'s str> {
        let b = &self.text.as_bytes()[..end];
        if b.get(at) != Some(&b'[') {
            return None;
        }
        let skip = |pos| gap(b, pos, self.escape, |_, _, _| {});
        let mut pos = skip(at + 1);
        let mut program: Option<&str> = None;
        loop {
            match b.get(pos) {
                Some(b']') if skip(pos + 1) == end => return Some(program.unwrap_or("")),
                Some(b'"') => (),
                None => return Some(""),
                _ => return None,
            }
            pos += 1;
            let start = pos;
            while let Some(offset) = memchr2(b'"', b'\\', &b[pos..]) {
                pos += offset;
                if b[pos] == b'"' {
                    break;
                }
                pos = (pos + 2).min(end);
            }
            if b.get(pos) != Some(&b'"') {
                return Some("");
            }
            let arg = &self.text[start..pos];
            if program.is_none()
                || (program.is_some_and(|path| path.rsplit('/').next() == Some("env"))
                    && !arg.starts_with('-')
                    && !arg.contains('='))
            {
                program = Some(arg);
            }
            pos = skip(pos + 1);
            match b.get(pos) {
                Some(b',') => pos = skip(pos + 1),
                Some(b']') if skip(pos + 1) == end => return program,
                None => return Some(""),
                _ => return None,
            }
        }
    }

    pub(super) fn arguments(&mut self, range: Range<usize>, mode: Mode) {
        let mut at = self.skip(range.start, range.end);
        while at < range.end {
            let stop = self.word(at, range.end, mode);
            at = self.skip(stop, range.end);
        }
    }

    pub(super) fn word(&mut self, mut at: usize, end: usize, mode: Mode) -> usize {
        let text = &self.text[..end];
        let b = text.as_bytes();
        let expand = !matches!(mode, Mode::Exec | Mode::Opaque);
        let escape = if matches!(mode, Mode::Exec | Mode::Paths) {
            b'\\'
        } else {
            self.escape
        };

        // The colon in a registry port or a digest isn't a tag separator.
        let image = if mode == Mode::Image {
            text[at..].split_ascii_whitespace().next().unwrap_or("")
        } else {
            ""
        };
        let name = image.split('@').next().unwrap_or("");
        let tag = at + name.rfind('/').map_or(0, |i| i + 1);
        let digest = at + name.len();
        let special = name.len() < image.len() && text[tag..digest].contains(':');
        while at < end {
            let ch = b[at];
            if ch.is_ascii_whitespace() || continuation(b, at, self.escape).is_some() {
                break;
            }
            match ch {
                b'\'' | b'"' => at = self.quoted(at, end, ch, escape, expand),
                b'$' if expand => at = self.expansion(at, end, None),
                _ if ch == escape => at = self.escape_at(at, end),
                b':' if mode == Mode::User => {
                    self.sink.token(Part::Separator, at..at + 1);
                    at += 1;
                }
                b':' | b'@' if mode == Mode::Image && at >= tag && at <= digest => {
                    self.sink.token(Part::Separator, at..at + 1);
                    if special {
                        self.sink.token(Part::Punctuation, at..at + 1);
                    }
                    at += 1;
                }
                _ => at += 1,
            }
        }
        at
    }

    fn escape_at(&mut self, at: usize, end: usize) -> usize {
        let stop = ascii::next_char(&self.text[..end], at + 1);
        if stop > at + 1 {
            self.sink.token(Part::Escape, at..stop);
        }
        stop
    }

    fn quoted(&mut self, start: usize, end: usize, quote: u8, escape: u8, expand: bool) -> usize {
        self.sink.open(Part::Quoted(quote), start);
        let mut at = start + 1;
        let b = &self.text.as_bytes()[..end];
        loop {
            let Some(i) = memchr3(quote, escape, b'$', &b[at..]) else {
                at = end;
                break;
            };
            at += i;
            if b[at] == quote {
                at += 1;
                break;
            }
            if continuation(b, at, self.escape).is_some() {
                at = self.skip(at, end);
            } else if b[at] == escape {
                at = self.escape_at(at, end);
            } else if expand && quote == b'"' {
                at = self.expansion(at, end, Some(quote));
            } else {
                at += 1;
            }
        }
        self.sink.close(at);
        at
    }

    /// Nested defaults such as ${A:-${B}} only require a counter. Each
    /// expansion remains inside its enclosing string even on unfinished input.
    pub(super) fn expansion(&mut self, mut at: usize, end: usize, quote: Option<u8>) -> usize {
        let b = &self.text.as_bytes()[..end];
        let mut depth = 0;
        loop {
            let braced = b.get(at + 1) == Some(&b'{');
            let start = at + 1 + usize::from(braced);
            if b.get(start)
                .is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_')
            {
                self.sink.open(Part::Expansion, at);
                self.sink.token(Part::Punctuation, at..at + 1);
                if braced {
                    self.sink.token(Part::Punctuation, at + 1..start);
                    depth += 1;
                }
                at = start + ascii::word_len(&b[start..]);
                if b[start].is_ascii_uppercase()
                    && b[start..at].iter().all(|ch| !ch.is_ascii_lowercase())
                {
                    self.sink.token(Part::Constant, start..at);
                }
                if !braced {
                    self.sink.close(at);
                }
            } else {
                at += 1;
            }
            while depth > 0 {
                let Some(&ch) = b.get(at) else { break };
                if Some(ch) == quote || quote.is_none() && ch.is_ascii_whitespace() {
                    break;
                }
                match ch {
                    b'$' => break,
                    b'}' => {
                        self.sink.token(Part::Punctuation, at..at + 1);
                        at += 1;
                        self.sink.close(at);
                        depth -= 1;
                    }
                    _ if ch == self.escape => at = self.escape_at(at, end),
                    _ => at += 1,
                }
            }
            if depth == 0 || b.get(at) != Some(&b'$') {
                for _ in 0..depth {
                    self.sink.close(at);
                }
                return at;
            }
        }
    }
}
