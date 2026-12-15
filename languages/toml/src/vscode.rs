//! Native CST contexts and lexical refinements for the TOML TextMate vocabulary.

use std::ops::Range;

use lumink_core::{InvalidOutput, VscodeSyntax, VscodeSyntaxBuilder};
use taplo::syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

use crate::{
    collect::TokenRole,
    syntax::{self, Escape},
};

pub(super) struct Collector<'source> {
    source: &'source str,
    layers: VscodeSyntaxBuilder,
    containers: Vec<u32>,
}

impl<'source> Collector<'source> {
    pub fn new(source: &'source str) -> Self {
        let mut layers = VscodeSyntaxBuilder::new();
        layers.push_layer(0..source.len() as u32, &["source.toml"]);
        Self {
            source,
            layers,
            containers: Vec::new(),
        }
    }

    pub fn finish(self) -> Result<VscodeSyntax, InvalidOutput> {
        let Self {
            source,
            layers,
            containers,
        } = self;
        drop(containers);
        layers.finish(source)
    }

    pub fn node(&mut self, node: &SyntaxNode) {
        use SyntaxKind as K;
        let mut range = node_range(node);
        self.advance(range.start);
        let scope: &'static [&'static str] = match node.kind() {
            K::ENTRY => {
                let Some(equals) = node
                    .children_with_tokens()
                    .filter_map(|element| element.into_token())
                    .find(|token| token.kind() == K::EQ)
                else {
                    return;
                };
                range.start = self.prefix_start(range.start);
                range.end = token_range(&equals).end;
                &["meta.entry.toml"]
            }
            K::TABLE_HEADER | K::TABLE_ARRAY_HEADER => {
                let Some(end) = node
                    .children_with_tokens()
                    .filter_map(|element| element.into_token())
                    .filter(|token| token.kind() == K::BRACKET_END)
                    .last()
                else {
                    return;
                };
                range.start = self.prefix_start(range.start);
                range.end = token_range(&end).end;
                if node.kind() == K::TABLE_HEADER {
                    &["meta.table.toml"]
                } else {
                    &["meta.array.table.toml"]
                }
            }
            K::ARRAY | K::INLINE_TABLE => {
                self.containers.push(range.end);
                if node.kind() == K::ARRAY {
                    &["meta.array.toml"]
                } else {
                    &["meta.table.inline.toml"]
                }
            }
            _ => return,
        };
        self.layer(range, scope);
    }

    pub fn token(&mut self, token: &SyntaxToken, role: TokenRole) {
        use SyntaxKind as K;
        let range = token_range(token);
        self.advance(range.start);
        if token.kind() == K::COMMENT {
            self.comment(token, range);
            return;
        }
        if role.key {
            let scope: &'static [&'static str] = match token.kind() {
                K::WHITESPACE | K::NEWLINE => return,
                K::PERIOD => &["punctuation.separator.dot.toml"],
                _ => match role.header {
                    Some(K::TABLE_HEADER) => &["support.type.property-name.table.toml"],
                    Some(K::TABLE_ARRAY_HEADER) => &["support.type.property-name.array.toml"],
                    _ => &["support.type.property-name.toml"],
                },
            };
            self.layer(range, scope);
            return;
        }
        let scope: &'static [&'static str] = match token.kind() {
            K::STRING => &["string.quoted.single.basic.line.toml"],
            K::STRING_LITERAL => &["string.quoted.single.literal.line.toml"],
            K::MULTI_LINE_STRING => &["string.quoted.triple.basic.block.toml"],
            K::MULTI_LINE_STRING_LITERAL => &["string.quoted.triple.literal.block.toml"],
            K::INTEGER => &["constant.numeric.integer.toml"],
            K::INTEGER_HEX => &["constant.numeric.hex.toml"],
            K::INTEGER_OCT => &["constant.numeric.oct.toml"],
            K::INTEGER_BIN => &["constant.numeric.bin.toml"],
            K::FLOAT => match token.text().trim_start_matches(['+', '-']) {
                "inf" => &["constant.numeric.inf.toml"],
                "nan" => &["constant.numeric.nan.toml"],
                _ => &["constant.numeric.float.toml"],
            },
            K::BOOL => &["constant.language.boolean.toml"],
            K::DATE_TIME_OFFSET => &["constant.other.time.datetime.offset.toml"],
            K::DATE_TIME_LOCAL => {
                if token.text().as_bytes().get(10) != Some(&b'T') {
                    self.layer(
                        range.start..range.start + 10,
                        &["constant.other.time.date.toml"],
                    );
                    self.layer(
                        range.start + 11..range.end,
                        &["constant.other.time.time.toml"],
                    );
                    return;
                }
                &["constant.other.time.datetime.local.toml"]
            }
            K::DATE => &["constant.other.time.date.toml"],
            K::TIME => &["constant.other.time.time.toml"],
            K::EQ => &["punctuation.eq.toml"],
            K::BRACKET_START | K::BRACKET_END => match role.parent {
                Some(K::TABLE_HEADER) => &["punctuation.definition.table.toml"],
                Some(K::TABLE_ARRAY_HEADER) => &["punctuation.definition.array.table.toml"],
                Some(K::ARRAY) => &["punctuation.definition.array.toml"],
                _ => return,
            },
            K::BRACE_START | K::BRACE_END => &["punctuation.definition.table.inline.toml"],
            K::COMMA => match role.parent {
                Some(K::ARRAY) => &["punctuation.separator.array.toml"],
                Some(K::INLINE_TABLE) => &["punctuation.separator.table.inline.toml"],
                _ => return,
            },
            _ => return,
        };
        self.layer(range.clone(), scope);
        if matches!(token.kind(), K::STRING | K::MULTI_LINE_STRING) {
            syntax::escapes(token.text(), range.start, |range, kind| {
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

    fn layer(&mut self, range: Range<u32>, scopes: &'static [&'static str]) {
        self.layers.push_layer(range, scopes);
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

    fn advance(&mut self, start: u32) {
        while self.containers.last().is_some_and(|&end| end <= start) {
            self.containers.pop();
        }
    }

    fn comment(&mut self, token: &SyntaxToken, range: Range<u32>) {
        let directive = self.containers.is_empty() && token.text().starts_with("#:");
        self.layer(
            range.clone(),
            if directive {
                &["meta.preprocessor.toml"]
            } else {
                &["comment.line.number-sign.toml"]
            },
        );
        self.layer(
            range.start..range.start + 1,
            if directive {
                &["punctuation.definition.meta.preprocessor.toml"]
            } else {
                &["punctuation.definition.comment.toml"]
            },
        );
    }
}

fn node_range(node: &SyntaxNode) -> Range<u32> {
    let range = node.text_range();
    range.start().into()..range.end().into()
}

fn token_range(token: &SyntaxToken) -> Range<u32> {
    let range = token.text_range();
    range.start().into()..range.end().into()
}
