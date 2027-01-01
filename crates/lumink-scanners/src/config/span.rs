//! Borrowed input slices with absolute offsets. Only split at UTF-8 boundaries.

use memchr::memchr2_iter;
use std::ops::Range;

use crate::ascii;

#[derive(Clone, Copy)]
pub(super) struct Span<'a> {
    pub text: &'a str,
    start: usize,
}

impl<'a> Span<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Self { text, start: 0 }
    }

    /// Skip empty lines and a leading BOM without shifting document coordinates.
    pub(super) fn lines(self) -> impl Iterator<Item = Self> {
        let mut start = if self.start == 0 && self.text.starts_with('\u{feff}') {
            '\u{feff}'.len_utf8()
        } else {
            0
        };
        memchr2_iter(b'\r', b'\n', self.text.as_bytes())
            .chain(std::iter::once(self.text.len()))
            .filter_map(move |end| {
                let from = start;
                start = end + 1;
                (from < end).then(|| Self {
                    text: &self.text[from..end],
                    start: self.start + from,
                })
            })
    }

    pub(super) fn range(self) -> Range<usize> {
        self.start..self.start + self.text.len()
    }

    pub(super) fn split(self, at: usize) -> (Self, Self) {
        let (left, right) = self.text.split_at(at);
        (
            Self { text: left, ..self },
            Self {
                text: right,
                start: self.start + at,
            },
        )
    }

    pub(super) fn split_ascii_word(self) -> (Self, Self) {
        self.split(ascii::word_len(self.text.as_bytes()))
    }

    /// Split before an unescaped ASCII delimiter. The search must include
    /// backslashes so the byte following a backslash is skipped.
    pub(super) fn split_unescaped(self, find: impl Fn(&[u8]) -> Option<usize>) -> (Self, Self) {
        let bytes = self.text.as_bytes();
        let mut start = 0;
        while start < bytes.len() {
            let Some(offset) = find(&bytes[start..]) else {
                break;
            };
            let at = start + offset;
            if bytes[at] != b'\\' {
                return self.split(at);
            }
            // UTF-8 continuation bytes cannot match an ASCII delimiter.
            start = at + 2;
        }
        self.split(bytes.len())
    }

    /// Return the consumed prefix when a scanner hands back the remaining tail.
    pub(super) fn before(self, tail: Self) -> Self {
        self.split(tail.start - self.start).0
    }

    pub(super) fn skip_spaces(self) -> Self {
        self.split(ascii::skip_spaces(self.text.as_bytes())).1
    }

    pub(super) fn trim_end_spaces(self) -> Self {
        let bytes = self.text.as_bytes();
        let mut end = bytes.len();
        while end > 0 && matches!(bytes[end - 1], b' ' | b'\t') {
            end -= 1;
        }
        self.split(end).0
    }
}
