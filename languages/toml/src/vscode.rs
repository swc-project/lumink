//! Build TextMate scopes in source order, reserving each parent before its children.

use lumink_core::{ByteRange, InvalidOutput, VscodeSyntax};
use toml_parser::decoder::{Encoding, IntegerRadix};

use crate::syntax::{self, DateTimeKind, Escape, Header, Kind};
use scope_ids::{Builder, Scopes, scopes};

lumink_scope_macros::scope_catalog!(crate::vscode);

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
            layers: vec![((0..source.len() as u32).into(), scopes!("source.toml"))],
            pending: None,
            containers: Vec::new(),
        }
    }

    pub fn finish(self) -> Result<VscodeSyntax, InvalidOutput> {
        self.layers
            .into_iter()
            .collect::<Builder>()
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
                        Header::Table => scopes!("meta.table.toml"),
                        Header::ArrayOfTables => scopes!("meta.array.table.toml"),
                    },
                );
                header_bracket_scope(header)
            }
            K::HeaderClose(header) => {
                self.end_prefix(range.end);
                header_bracket_scope(header)
            }
            K::Key(Some(Header::Table)) => scopes!("support.type.property-name.table.toml"),
            K::Key(Some(Header::ArrayOfTables)) => {
                scopes!("support.type.property-name.array.toml")
            }
            K::Key(None) => {
                if self.pending.is_none() {
                    self.begin_prefix(range.start, scopes!("meta.entry.toml"));
                }
                scopes!("support.type.property-name.toml")
            }
            K::Dot => scopes!("punctuation.separator.dot.toml"),
            K::Equals => {
                self.end_prefix(range.end);
                scopes!("punctuation.eq.toml")
            }
            K::ArrayOpen => {
                self.open(Container::Array, range.start, scopes!("meta.array.toml"));
                scopes!("punctuation.definition.array.toml")
            }
            K::ArrayClose => {
                self.close(range.end);
                scopes!("punctuation.definition.array.toml")
            }
            K::InlineTableOpen => {
                self.open(
                    Container::InlineTable,
                    range.start,
                    scopes!("meta.table.inline.toml"),
                );
                scopes!("punctuation.definition.table.inline.toml")
            }
            K::InlineTableClose => {
                self.close(range.end);
                scopes!("punctuation.definition.table.inline.toml")
            }
            K::Comma => {
                self.pending = None;
                match self.containers.last() {
                    Some((Container::Array, _)) => scopes!("punctuation.separator.array.toml"),
                    Some((Container::InlineTable, _)) => {
                        scopes!("punctuation.separator.table.inline.toml")
                    }
                    None => return,
                }
            }
            K::String(Encoding::BasicString) => scopes!("string.quoted.single.basic.line.toml"),
            K::String(Encoding::LiteralString) => {
                scopes!("string.quoted.single.literal.line.toml")
            }
            K::String(Encoding::MlBasicString) => {
                scopes!("string.quoted.triple.basic.block.toml")
            }
            K::String(Encoding::MlLiteralString) => {
                scopes!("string.quoted.triple.literal.block.toml")
            }
            K::Integer(IntegerRadix::Dec) => scopes!("constant.numeric.integer.toml"),
            K::Integer(IntegerRadix::Hex) => scopes!("constant.numeric.hex.toml"),
            K::Integer(IntegerRadix::Oct) => scopes!("constant.numeric.oct.toml"),
            K::Integer(IntegerRadix::Bin) => scopes!("constant.numeric.bin.toml"),
            K::Float => match text.trim_start_matches(['+', '-']) {
                "inf" => scopes!("constant.numeric.inf.toml"),
                "nan" => scopes!("constant.numeric.nan.toml"),
                _ => scopes!("constant.numeric.float.toml"),
            },
            K::Boolean => scopes!("constant.language.boolean.toml"),
            K::DateTime => match syntax::date_time_kind(text) {
                DateTimeKind::Date => scopes!("constant.other.time.date.toml"),
                DateTimeKind::Time => scopes!("constant.other.time.time.toml"),
                DateTimeKind::Offset => scopes!("constant.other.time.datetime.offset.toml"),
                DateTimeKind::Local { separator: b'T' } => {
                    scopes!("constant.other.time.datetime.local.toml")
                }
                DateTimeKind::Local { .. } => {
                    // TextMate splits local timestamps separated by a space or lowercase t.
                    self.layer(
                        (range.start..range.start + 10).into(),
                        scopes!("constant.other.time.date.toml"),
                    );
                    self.layer(
                        (range.start + 11..range.end).into(),
                        scopes!("constant.other.time.time.toml"),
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
                        Escape::Valid | Escape::TextMateOnly => {
                            scopes!("constant.character.escape.toml")
                        }
                        Escape::Invalid => scopes!("invalid.illegal.escape.toml"),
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
                scopes!("meta.preprocessor.toml")
            } else {
                scopes!("comment.line.number-sign.toml")
            },
        );
        self.layer(
            (range.start..range.start + 1).into(),
            if directive {
                scopes!("punctuation.definition.meta.preprocessor.toml")
            } else {
                scopes!("punctuation.definition.comment.toml")
            },
        );
    }
}

fn header_bracket_scope(header: Header) -> Scopes {
    match header {
        Header::Table => scopes!("punctuation.definition.table.toml"),
        Header::ArrayOfTables => scopes!("punctuation.definition.array.table.toml"),
    }
}
