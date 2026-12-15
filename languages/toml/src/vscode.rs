//! Build TextMate scopes in source order, reserving each parent before its children.

use lumink_core::{ByteRange, InvalidOutput, VscodeSyntax, VscodeSyntaxBuilder};
use toml_parser::decoder::{Encoding, IntegerRadix};

use crate::syntax::{self, DateTimeKind, Escape, Header, Kind};

type Scopes = &'static [&'static str];

#[derive(Clone, Copy)]
enum Container {
    Array,
    InlineTable,
}

pub(super) struct Collector<'source> {
    source: &'source str,
    layers: Vec<(ByteRange, Scopes)>,
    pending: Option<usize>,
    containers: Vec<(Container, usize)>,
}

impl<'source> Collector<'source> {
    pub fn new(source: &'source str) -> Self {
        Self {
            source,
            layers: vec![((0..source.len() as u32).into(), &["source.toml"])],
            pending: None,
            containers: Vec::new(),
        }
    }

    pub fn finish(self) -> Result<VscodeSyntax, InvalidOutput> {
        self.layers
            .into_iter()
            .collect::<VscodeSyntaxBuilder>()
            .finish(self.source)
    }

    pub fn token(&mut self, kind: Kind, range: ByteRange, text: &str) {
        use Kind as K;
        let scope: Scopes = match kind {
            K::Newline => {
                self.pending = None;
                return;
            }
            K::Comment => {
                self.comment(text, range);
                return;
            }
            K::HeaderOpen(header) => {
                self.begin_prefix(
                    range.start,
                    match header {
                        Header::Table => &["meta.table.toml"],
                        Header::ArrayOfTables => &["meta.array.table.toml"],
                    },
                );
                header_bracket_scope(header)
            }
            K::HeaderClose(header) => {
                self.end_prefix(range.end);
                header_bracket_scope(header)
            }
            K::Key(Some(Header::Table)) => &["support.type.property-name.table.toml"],
            K::Key(Some(Header::ArrayOfTables)) => &["support.type.property-name.array.toml"],
            K::Key(None) => {
                if self.pending.is_none() {
                    self.begin_prefix(range.start, &["meta.entry.toml"]);
                }
                &["support.type.property-name.toml"]
            }
            K::Dot => &["punctuation.separator.dot.toml"],
            K::Equals => {
                self.end_prefix(range.end);
                &["punctuation.eq.toml"]
            }
            K::ArrayOpen => {
                self.open(Container::Array, range.start, &["meta.array.toml"]);
                &["punctuation.definition.array.toml"]
            }
            K::ArrayClose => {
                self.close(range.end);
                &["punctuation.definition.array.toml"]
            }
            K::InlineTableOpen => {
                self.open(
                    Container::InlineTable,
                    range.start,
                    &["meta.table.inline.toml"],
                );
                &["punctuation.definition.table.inline.toml"]
            }
            K::InlineTableClose => {
                self.close(range.end);
                &["punctuation.definition.table.inline.toml"]
            }
            K::Comma => {
                self.pending = None;
                match self.containers.last() {
                    Some((Container::Array, _)) => &["punctuation.separator.array.toml"],
                    Some((Container::InlineTable, _)) => {
                        &["punctuation.separator.table.inline.toml"]
                    }
                    None => return,
                }
            }
            K::String(Encoding::BasicString) => &["string.quoted.single.basic.line.toml"],
            K::String(Encoding::LiteralString) => &["string.quoted.single.literal.line.toml"],
            K::String(Encoding::MlBasicString) => &["string.quoted.triple.basic.block.toml"],
            K::String(Encoding::MlLiteralString) => &["string.quoted.triple.literal.block.toml"],
            K::Integer(IntegerRadix::Dec) => &["constant.numeric.integer.toml"],
            K::Integer(IntegerRadix::Hex) => &["constant.numeric.hex.toml"],
            K::Integer(IntegerRadix::Oct) => &["constant.numeric.oct.toml"],
            K::Integer(IntegerRadix::Bin) => &["constant.numeric.bin.toml"],
            K::Float => match text.trim_start_matches(['+', '-']) {
                "inf" => &["constant.numeric.inf.toml"],
                "nan" => &["constant.numeric.nan.toml"],
                _ => &["constant.numeric.float.toml"],
            },
            K::Boolean => &["constant.language.boolean.toml"],
            K::DateTime => match syntax::date_time_kind(text) {
                DateTimeKind::Date => &["constant.other.time.date.toml"],
                DateTimeKind::Time => &["constant.other.time.time.toml"],
                DateTimeKind::Offset => &["constant.other.time.datetime.offset.toml"],
                DateTimeKind::Local { separator: b'T' } => {
                    &["constant.other.time.datetime.local.toml"]
                }
                DateTimeKind::Local { .. } => {
                    // TextMate splits local timestamps separated by a space or lowercase t.
                    self.layer(
                        (range.start..range.start + 10).into(),
                        &["constant.other.time.date.toml"],
                    );
                    self.layer(
                        (range.start + 11..range.end).into(),
                        &["constant.other.time.time.toml"],
                    );
                    return;
                }
            },
        };
        if range.is_empty() {
            return;
        }
        let start = range.start;
        self.layer(range, scope);
        if matches!(
            kind,
            K::String(Encoding::BasicString | Encoding::MlBasicString)
        ) {
            syntax::escapes(text, start, |range, kind| {
                self.layer(
                    range,
                    match kind {
                        Escape::Valid | Escape::TextMateOnly => &["constant.character.escape.toml"],
                        Escape::Invalid => &["invalid.illegal.escape.toml"],
                    },
                );
            });
        }
    }

    fn layer(&mut self, range: ByteRange, scopes: Scopes) {
        self.layers.push((range, scopes));
    }

    // Until the equals sign or closing bracket arrives, leave the layer
    // empty so that an incomplete entry cannot cover the following line.
    fn begin_prefix(&mut self, start: u32, scope: Scopes) {
        let start = self.prefix_start(start);
        self.pending = Some(self.layers.len());
        self.layer(ByteRange { start, end: start }, scope);
    }

    fn end_prefix(&mut self, end: u32) {
        if let Some(index) = self.pending.take() {
            self.layers[index].0.end = end;
        }
    }

    fn open(&mut self, container: Container, start: u32, scopes: Scopes) {
        self.pending = None;
        self.containers.push((container, self.layers.len()));
        self.layer(
            ByteRange {
                start,
                end: self.source.len() as u32,
            },
            scopes,
        );
    }

    fn close(&mut self, end: u32) {
        self.pending = None;
        if let Some((_, index)) = self.containers.pop() {
            self.layers[index].0.end = end;
        }
    }

    fn prefix_start(&self, start: u32) -> u32 {
        let prefix = &self.source.as_bytes()[..start as usize];
        (prefix.len()
            - prefix
                .iter()
                .rev()
                .take_while(|&&byte| matches!(byte, b' ' | b'\t'))
                .count()) as u32
    }

    fn comment(&mut self, text: &str, range: ByteRange) {
        let directive = self.containers.is_empty() && text.starts_with("#:");
        self.layer(
            range,
            if directive {
                &["meta.preprocessor.toml"]
            } else {
                &["comment.line.number-sign.toml"]
            },
        );
        self.layer(
            (range.start..range.start + 1).into(),
            if directive {
                &["punctuation.definition.meta.preprocessor.toml"]
            } else {
                &["punctuation.definition.comment.toml"]
            },
        );
    }
}

fn header_bracket_scope(header: Header) -> Scopes {
    match header {
        Header::Table => &["punctuation.definition.table.toml"],
        Header::ArrayOfTables => &["punctuation.definition.array.table.toml"],
    }
}
