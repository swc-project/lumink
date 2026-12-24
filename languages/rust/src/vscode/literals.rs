//! Project Rust's literal and comment boundaries onto TextMate scopes.

use ra_ap_syntax::SyntaxKind;

use crate::literal::Literal;

use super::{Projection, Scopes, Token, scopes};

impl Projection<'_> {
    pub(super) fn comment(&mut self, token: Token<'_>) {
        if token.text.starts_with("//") {
            let documentation = token.kind != SyntaxKind::COMMENT;
            self.add(
                (token.start..token.end()).into(),
                if documentation {
                    scopes!("comment.line.documentation.rust")
                } else {
                    scopes!("comment.line.double-slash.rust")
                },
            );
            self.add(
                (token.start..token.start + if documentation { 3 } else { 2 }).into(),
                scopes!("punctuation.definition.comment.rust"),
            );
            return;
        }
        // Rust's lexer retains nested comments as one token. Record each
        // delimiter pair once so the scope stack retains the nesting depth.
        let bytes = token.text.as_bytes();
        let mut stack = Vec::new();
        let mut index = 0;
        while index + 1 < bytes.len() {
            if bytes[index..].starts_with(b"/*") {
                let layer = self.layers.len();
                let documentation = bytes[index..].starts_with(b"/*!")
                    || (bytes[index..].starts_with(b"/**")
                        && !matches!(bytes.get(index + 3), Some(b'*' | b'/')));
                self.add(
                    (token.start + index as u32..token.end()).into(),
                    if documentation {
                        scopes!("comment.block.documentation.rust")
                    } else {
                        scopes!("comment.block.rust")
                    },
                );
                stack.push(layer);
                index += 2;
            } else if bytes[index..].starts_with(b"*/") {
                if let Some(layer) = stack.pop() {
                    self.layers[layer].range.end = token.start + index as u32 + 2;
                }
                index += 2;
            } else {
                index += 1;
            }
        }
    }

    pub(super) fn number(&mut self, token: Token<'_>) {
        let text = token.text;
        let scope = if text.starts_with("0x") {
            scopes!("constant.numeric.hex.rust")
        } else if text.starts_with("0o") {
            scopes!("constant.numeric.oct.rust")
        } else if text.starts_with("0b") {
            scopes!("constant.numeric.bin.rust")
        } else {
            scopes!("constant.numeric.decimal.rust")
        };
        let decimal = scope == scopes!("constant.numeric.decimal.rust");
        self.add((token.start..token.end()).into(), scope);
        let suffix = [
            "isize", "usize", "i128", "u128", "i16", "i32", "i64", "u16", "u32", "u64", "i8", "u8",
            "f16", "f32", "f64", "f128",
        ]
        .into_iter()
        .find(|suffix| text.ends_with(suffix) && (decimal || !suffix.starts_with('f')));
        let end = suffix.map_or(text.len(), |suffix| text.len() - suffix.len());
        if decimal {
            let exponent = text[..end].find(['e', 'E']);
            if let Some(exponent) = exponent {
                self.add(
                    (token.start..token.start + exponent as u32).into(),
                    scopes!("constant.numeric.decimal.exponent.mantissa.rust"),
                );
            }
            if let Some(dot) = text[..end].find('.') {
                self.add(
                    (token.start + dot as u32..token.start + dot as u32 + 1).into(),
                    scopes!("punctuation.separator.dot.decimal.rust"),
                );
            }
            if let Some(exponent) = exponent {
                self.add(
                    (token.start + exponent as u32..token.start + exponent as u32 + 1).into(),
                    scopes!("keyword.operator.exponent.rust"),
                );
                let sign = exponent + 1;
                if text
                    .as_bytes()
                    .get(sign)
                    .is_some_and(|byte| matches!(byte, b'+' | b'-'))
                {
                    self.add(
                        (token.start + sign as u32..token.start + sign as u32 + 1).into(),
                        scopes!("keyword.operator.exponent.sign.rust"),
                    );
                }
            }
        }
        if suffix.is_some() {
            self.add(
                (token.start + end as u32..token.end()).into(),
                scopes!("storage.type.numeric.rust"),
            );
        }
    }

    pub(super) fn string(&mut self, token: Token<'_>) {
        let Some(literal) = Literal::new(token.kind, token.text) else {
            return;
        };
        let quote = literal.body.start - 1;
        let prefix = &token.text[..quote];
        let character = matches!(token.kind, SyntaxKind::CHAR | SyntaxKind::BYTE);
        let (outer, prefix_scope) = match token.kind {
            SyntaxKind::C_STRING if literal.raw => (
                scopes!("string.quoted.double.c.raw.rust"),
                scopes!("string.quoted.c.raw.rust"),
            ),
            SyntaxKind::C_STRING => (
                scopes!("string.quoted.double.c.rust"),
                scopes!("string.quoted.c.rust"),
            ),
            SyntaxKind::CHAR | SyntaxKind::BYTE => (
                scopes!("string.quoted.single.char.rust"),
                scopes!("string.quoted.byte.raw.rust"),
            ),
            _ => (
                scopes!("string.quoted.double.rust"),
                scopes!("string.quoted.byte.raw.rust"),
            ),
        };
        self.add((token.start..token.end()).into(), outer);
        let end = prefix.find('#').unwrap_or(prefix.len());
        if !prefix.is_empty() {
            self.add((token.start..token.start + end as u32).into(), prefix_scope);
        }
        if literal.raw {
            self.add(
                (token.start + end as u32..token.start + quote as u32).into(),
                scopes!("punctuation.definition.string.raw.rust"),
            );
        }
        let quote_scope: Scopes = if character {
            scopes!("punctuation.definition.char.rust")
        } else {
            scopes!("punctuation.definition.string.rust")
        };
        self.add(
            (token.start + quote as u32..token.start + quote as u32 + 1).into(),
            quote_scope,
        );
        let end_quote = literal.body.end;
        let interpolation = token.kind == SyntaxKind::STRING && !literal.raw;
        let mut cursor = literal.body.start;
        literal.escapes(|range, valid| {
            if interpolation {
                self.interpolations(token, cursor, range.start);
            }
            cursor = range.end;
            let start = token.start + range.start as u32;
            let end = token.start + range.end as u32;
            if !valid {
                self.add((start..end).into(), scopes!("invalid.illegal.escape.rust"));
                return;
            }
            self.add(
                (start..end).into(),
                scopes!("constant.character.escape.rust"),
            );
            self.add(
                (start..start + 1).into(),
                scopes!("constant.character.escape.backslash.rust"),
            );
            match token.text.as_bytes()[range.start + 1] {
                b'x' => self.add(
                    (start + 1..end).into(),
                    scopes!("constant.character.escape.bit.rust"),
                ),
                b'u' => {
                    self.add(
                        (start + 1..end).into(),
                        scopes!("constant.character.escape.unicode.rust"),
                    );
                    for offset in [start + 2, end - 1] {
                        self.add(
                            (offset..offset + 1).into(),
                            scopes!("constant.character.escape.unicode.punctuation.rust"),
                        );
                    }
                }
                _ => {}
            }
        });
        if interpolation {
            self.interpolations(token, cursor, end_quote);
        }
        if end_quote < token.text.len() {
            let close = token.start + end_quote as u32;
            self.add((close..close + 1).into(), quote_scope);
            if literal.raw {
                self.add(
                    (close + 1..close + 1 + (quote - end) as u32).into(),
                    scopes!("punctuation.definition.string.raw.rust"),
                );
            }
        }
    }

    fn interpolations(&mut self, token: Token<'_>, mut index: usize, end: usize) {
        let bytes = token.text.as_bytes();
        while index < end {
            if bytes[index] == b'{' {
                let mut close = index + 1;
                while close < end && !matches!(bytes[close], b'{' | b'}' | b'"' | b'\r' | b'\n') {
                    close += 1;
                }
                if close < end && bytes[close] == b'}' {
                    self.add(
                        (token.start + index as u32..token.start + close as u32 + 1).into(),
                        scopes!("meta.interpolation.rust"),
                    );
                    for offset in [index, close] {
                        self.add(
                            (token.start + offset as u32..token.start + offset as u32 + 1).into(),
                            scopes!("punctuation.definition.interpolation.rust"),
                        );
                    }
                    index = close + 1;
                    continue;
                }
            }
            index += 1;
        }
    }
}
