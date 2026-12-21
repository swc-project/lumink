//! Literal contents in token-relative UTF-8 bytes for both projections.

use std::ops::Range;

use ra_ap_syntax::{SyntaxKind, unescape};

pub(super) struct Literal<'a> {
    pub kind: SyntaxKind,
    pub text: &'a str,
    pub body: Range<usize>,
    pub raw: bool,
}

impl<'a> Literal<'a> {
    pub fn new(kind: SyntaxKind, text: &'a str) -> Option<Self> {
        let quote = text.find(['\'', '"'])?;
        let prefix = &text[..quote];
        let raw = prefix.contains('r');
        let start = quote + 1;
        // A token may include a suffix, or end mid-edit without a closing
        // delimiter. An escaped quote in an unfinished string isn't its end.
        let end = text
            .rfind(text.as_bytes()[quote] as char)
            .filter(|&end| {
                if end < start {
                    return false;
                }
                if raw {
                    let hashes = prefix.trim_start_matches(['b', 'c', 'r']);
                    text[end + 1..].starts_with(hashes)
                } else {
                    text[..end]
                        .bytes()
                        .rev()
                        .take_while(|&c| c == b'\\')
                        .count()
                        % 2
                        == 0
                }
            })
            .unwrap_or(text.len());
        Some(Self {
            kind,
            text,
            body: start..end,
            raw,
        })
    }

    pub fn escapes(&self, mut emit: impl FnMut(Range<usize>, bool)) {
        use SyntaxKind::{BYTE, BYTE_STRING, C_STRING, CHAR, STRING};

        let body = &self.text[self.body.clone()];
        if self.raw || !body.contains('\\') {
            return;
        }
        let base = self.body.start;
        let mut escape = |range: Range<usize>, valid: bool| {
            if body.as_bytes()[range.start] == b'\\' {
                emit(base + range.start..base + range.end, valid);
            }
        };
        match self.kind {
            CHAR => escape(0..body.len(), unescape::unescape_char(body).is_ok()),
            BYTE => escape(0..body.len(), unescape::unescape_byte(body).is_ok()),
            STRING => unescape::unescape_str(body, |range, value| escape(range, value.is_ok())),
            BYTE_STRING => {
                unescape::unescape_byte_str(body, |range, value| escape(range, value.is_ok()))
            }
            C_STRING => unescape::unescape_c_str(body, |range, value| escape(range, value.is_ok())),
            _ => {}
        }
    }
}
