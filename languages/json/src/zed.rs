use lumink_core::{ByteRange, Capture, CaptureId, InvalidOutput, TokenStreams};
use swc_next_json_parser::EventKind;

use crate::{Escape, Projection};

macro_rules! captures {
    ($($kind:ident => $name:literal),+ $(,)?) => {
        #[repr(u32)]
        enum Kind { $($kind),+ }
        pub(super) const CAPTURE_NAMES: &[&str] = &[$($name),+];
    };
}
captures! {
    Comment => "comment",
    String => "string",
    Key => "property.json_key",
    Escape => "string.escape",
    Boolean => "boolean",
    Null => "constant.builtin",
    Operator => "operator",
    Number => "number",
    Bracket => "punctuation.bracket",
    Delimiter => "punctuation.delimiter",
}

pub(super) struct Collector<'a> {
    source: &'a str,
    captures: Vec<Capture>,
}

impl<'a> Collector<'a> {
    pub fn new(source: &'a str) -> Self {
        Self {
            source,
            captures: Vec::new(),
        }
    }

    fn push(&mut self, range: ByteRange, kind: Kind) {
        if !range.is_empty() {
            self.captures.push(Capture {
                range,
                kind: CaptureId(kind as u32),
            });
        }
    }
}

impl Projection for Collector<'_> {
    fn token(&mut self, kind: EventKind, mut range: ByteRange, escapes: &[Escape], complete: bool) {
        use EventKind::*;

        let capture = match kind {
            ObjectStart | ObjectEnd | ArrayStart | ArrayEnd => Kind::Bracket,
            Colon | Comma => Kind::Delimiter,
            LineComment | BlockComment => Kind::Comment,
            True | False => Kind::Boolean,
            Null => Kind::Null,
            Integer | Number => {
                if !complete {
                    range.end = crate::number_end(self.source, range);
                }
                if self.source.as_bytes()[range.start as usize] == b'-' {
                    self.push((range.start..range.start + 1).into(), Kind::Operator);
                    range.start += 1;
                }
                Kind::Number
            }
            // An unsplit key shares the string range and takes precedence.
            // A split key encloses its parts and must precede them.
            Key if escapes.is_empty() => {
                self.push(range, Kind::String);
                Kind::Key
            }
            Key | String => {
                if kind == Key {
                    self.push(range, Kind::Key);
                }
                let mut start = range.start;
                for escape in escapes {
                    self.push((start..escape.range.start).into(), Kind::String);
                    self.push(escape.range, Kind::Escape);
                    start = escape.range.end;
                }
                self.push((start..range.end).into(), Kind::String);
                return;
            }
            Invalid => return,
        };
        self.push(range, capture);
    }

    fn finish(self) -> Result<TokenStreams, InvalidOutput> {
        Ok(TokenStreams::Zed {
            captures: self.captures,
            semantic: Vec::new(),
        })
    }
}
