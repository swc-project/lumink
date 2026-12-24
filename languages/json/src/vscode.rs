//! Project parser events into source-ordered runs under the current container.

use lumink_core::{ByteRange, InvalidOutput, TokenStreams, VscodeSyntaxBuilder};
use swc_next_json_parser::EventKind;

use crate::{Escape, Projection};

type Scopes = &'static [&'static str];

macro_rules! scopes {
    ($comments:expr, $($name:literal),+ $(,)?) => {
        if $comments {
            &[$(concat!($name, ".json.comments")),+] as Scopes
        } else {
            &[$(concat!($name, ".json")),+] as Scopes
        }
    };
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Container {
    Array,
    Object,
    ObjectValue,
}

pub(super) struct Collector<'a> {
    source: &'a str,
    comments: bool,
    builder: VscodeSyntaxBuilder,
    stack: Vec<Container>,
    cursor: u32,
}

impl<'a> Collector<'a> {
    pub fn new(source: &'a str, comments: bool) -> Self {
        let mut builder = VscodeSyntaxBuilder::new();
        builder.enter_scopes(scopes!(comments, "source"));
        Self {
            source,
            comments,
            builder,
            stack: Vec::new(),
            cursor: 0,
        }
    }

    fn end_value(&mut self) {
        if let Some(parent @ Container::ObjectValue) = self.stack.last_mut() {
            self.builder.leave_scopes(1);
            *parent = Container::Object;
        }
    }

    // Gaps and block comments can cross lines. TextMate omits CR and LF
    // but keeps every other byte, including the BOM and malformed input.
    fn lines(&mut self, base: u32, end: u32) {
        let mut start = base;
        if start == end {
            return;
        }
        for (offset, &byte) in self.source.as_bytes()[start as usize..end as usize]
            .iter()
            .enumerate()
        {
            if matches!(byte, b'\r' | b'\n') {
                let at = base + offset as u32;
                self.content(start, at);
                start = at + 1;
            }
        }
        self.content(start, end);
    }

    fn content(&mut self, start: u32, end: u32) {
        if start < end {
            self.builder.push_scoped_run((start..end).into(), &[]);
        }
    }

    #[cold]
    fn invalid_number(&mut self, range: ByteRange) {
        let c = self.comments;
        let mut end = crate::number_end(self.source, range);
        // TextMate also requires digits after the decimal point.
        if self.source.as_bytes()[end as usize - 1] == b'.' {
            end -= 1;
        }
        self.builder
            .push_scoped_run((range.start..end).into(), scopes!(c, "constant.numeric"));
        if end == range.end {
            return;
        }
        let invalid = match self.stack.last() {
            Some(Container::Array) => scopes!(c, "invalid.illegal.expected-array-separator"),
            Some(_) => scopes!(c, "invalid.illegal.expected-dictionary-separator"),
            None => &[],
        };
        self.builder
            .push_scoped_run((end..range.end).into(), invalid);
    }

    fn string(&mut self, range: ByteRange, key: bool, escapes: &[Escape], terminated: bool) {
        let c = self.comments;
        let (outer, open, close) = if key {
            self.end_value();
            (
                scopes!(c, "string", "support.type.property-name"),
                scopes!(c, "punctuation.support.type.property-name.begin"),
                scopes!(c, "punctuation.support.type.property-name.end"),
            )
        } else {
            (
                scopes!(c, "string.quoted.double"),
                scopes!(c, "punctuation.definition.string.begin"),
                scopes!(c, "punctuation.definition.string.end"),
            )
        };
        self.builder.enter_scopes(outer);
        let mut start = range.start + 1;
        self.builder
            .push_scoped_run((range.start..start).into(), open);
        for escape in escapes {
            let scopes = if escape.valid {
                scopes!(c, "constant.character.escape")
            } else {
                scopes!(c, "invalid.illegal.unrecognized-string-escape")
            };
            self.content(start, escape.range.start);
            self.builder.push_scoped_run(escape.range, scopes);
            start = escape.range.end;
        }
        // Strings stop at a physical line break even during recovery.
        let end = range.end - u32::from(terminated);
        self.content(start, end);
        if terminated {
            self.builder.push_scoped_run((end..range.end).into(), close);
        }
        self.builder.leave_scopes(outer.len());
    }

    fn comment(&mut self, range: ByteRange, block: bool, terminated: bool) {
        let c = self.comments;
        let text = &self.source[range.start as usize..range.end as usize];
        let doc = block && text.starts_with("/**") && !text.starts_with("/**/");
        let outer: Scopes = if doc {
            scopes!(c, "comment.block.documentation")
        } else if block {
            scopes!(c, "comment.block")
        } else {
            &["comment.line.double-slash.js"]
        };
        let punctuation = scopes!(c, "punctuation.definition.comment");
        self.builder.enter_scopes(outer);
        let start = range.start + 2 + u32::from(doc);
        self.builder
            .push_scoped_run((range.start..start).into(), punctuation);
        if block && terminated {
            self.lines(start, range.end - 2);
            self.builder
                .push_scoped_run((range.end - 2..range.end).into(), punctuation);
        } else {
            self.lines(start, range.end);
        }
        self.builder.leave_scopes(1);
    }
}

impl Projection for Collector<'_> {
    fn token(&mut self, kind: EventKind, range: ByteRange, escapes: &[Escape], complete: bool) {
        use EventKind::*;

        let c = self.comments;
        // Unrecognized words stay in the surrounding gap. Their boundaries
        // do not split a run that has no token-specific scopes.
        if kind != Invalid {
            self.lines(self.cursor, range.start);
            self.cursor = range.end;
        }
        let scopes = match kind {
            ObjectStart => {
                self.stack.push(Container::Object);
                self.builder
                    .enter_scopes(scopes!(c, "meta.structure.dictionary"));
                scopes!(c, "punctuation.definition.dictionary.begin")
            }
            ArrayStart => {
                self.stack.push(Container::Array);
                self.builder
                    .enter_scopes(scopes!(c, "meta.structure.array"));
                scopes!(c, "punctuation.definition.array.begin")
            }
            ObjectEnd | ArrayEnd => {
                // The delimiter belongs to the container, outside its last value.
                self.end_value();
                let close = if kind == ArrayEnd {
                    scopes!(c, "punctuation.definition.array.end")
                } else {
                    scopes!(c, "punctuation.definition.dictionary.end")
                };
                self.builder.push_scoped_run(range, close);
                if self.stack.pop().is_some() {
                    self.builder.leave_scopes(1);
                }
                return;
            }
            Colon => {
                self.end_value();
                if let Some(parent @ Container::Object) = self.stack.last_mut() {
                    *parent = Container::ObjectValue;
                    self.builder
                        .enter_scopes(scopes!(c, "meta.structure.dictionary.value"));
                }
                scopes!(c, "punctuation.separator.dictionary.key-value")
            }
            Comma => {
                // The dictionary value includes its trailing comma.
                let separator = if self.stack.last() == Some(&Container::Array) {
                    scopes!(c, "punctuation.separator.array")
                } else {
                    scopes!(c, "punctuation.separator.dictionary.pair")
                };
                self.builder.push_scoped_run(range, separator);
                self.end_value();
                return;
            }
            Key | String => return self.string(range, kind == Key, escapes, complete),
            LineComment | BlockComment => {
                return self.comment(range, kind == BlockComment, complete);
            }
            True | False | Null => scopes!(c, "constant.language"),
            Integer | Number if !complete => return self.invalid_number(range),
            Integer | Number => scopes!(c, "constant.numeric"),
            Invalid => return,
        };
        self.builder.push_scoped_run(range, scopes);
    }

    fn finish(mut self) -> Result<TokenStreams, InvalidOutput> {
        self.lines(self.cursor, self.source.len() as u32);
        Ok(TokenStreams::Vscode {
            syntax: self.builder.finish(self.source)?,
            semantic: Vec::new(),
        })
    }
}
