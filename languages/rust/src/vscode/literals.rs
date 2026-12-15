//! Literal subranges retain their spelling, including unsupported C prefixes.

use super::{Projection, Scopes, Token};

impl Projection<'_> {
    pub(super) fn comment(&mut self, token: Token<'_>) {
        if token.text.starts_with("//") {
            let documentation = token.text.starts_with("///");
            self.add(
                (token.start..token.end()).into(),
                if documentation {
                    &["comment.line.documentation.rust"]
                } else {
                    &["comment.line.double-slash.rust"]
                },
            );
            self.add(
                (token.start..token.start + if documentation { 3 } else { 2 }).into(),
                &["punctuation.definition.comment.rust"],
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
                let empty = bytes[index..].starts_with(b"/**/");
                self.add(
                    (token.start + index as u32..token.end()).into(),
                    if !empty && bytes[index..].starts_with(b"/**") {
                        &["comment.block.documentation.rust"]
                    } else {
                        &["comment.block.rust"]
                    },
                );
                stack.push(layer);
                index += if empty {
                    2
                } else if bytes[index..].starts_with(b"/**") {
                    3
                } else {
                    2
                };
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
            &["constant.numeric.hex.rust"][..]
        } else if text.starts_with("0o") {
            &["constant.numeric.oct.rust"][..]
        } else if text.starts_with("0b") {
            &["constant.numeric.bin.rust"][..]
        } else {
            &["constant.numeric.decimal.rust"][..]
        };
        let decimal = scope == ["constant.numeric.decimal.rust"];
        let tail = &self.source[token.end() as usize..];
        let extends_dot = decimal
            && tail.starts_with('.')
            && tail[1..]
                .starts_with(|character: char| character.is_alphanumeric() || character == '_');
        let trailing_dot = decimal && text.ends_with('.');
        let number_end = if extends_dot {
            token.end() + 1
        } else {
            token.end() - u32::from(trailing_dot)
        };
        self.add((token.start..number_end).into(), scope);
        if extends_dot {
            self.add(
                (token.end()..token.end() + 1).into(),
                &["punctuation.separator.dot.decimal.rust"],
            );
            self.covered_until = token.end() + 1;
        } else if trailing_dot {
            self.add(
                (token.end() - 1..token.end()).into(),
                &["keyword.operator.access.dot.rust"],
            );
        }
        let suffix = [
            "isize", "usize", "i128", "u128", "i16", "i32", "i64", "u16", "u32", "u64", "f32",
            "f64", "i8", "u8",
        ]
        .into_iter()
        .find(|suffix| text.ends_with(suffix));
        let end = suffix.map_or(text.len(), |suffix| text.len() - suffix.len());
        if suffix.is_some() {
            self.add(
                (token.start + end as u32..token.end()).into(),
                &["entity.name.type.numeric.rust"],
            );
        }
        if scope == ["constant.numeric.decimal.rust"] {
            if let Some(dot) = text[..end].find('.')
                && !trailing_dot
            {
                self.add(
                    (token.start + dot as u32..token.start + dot as u32 + 1).into(),
                    &["punctuation.separator.dot.decimal.rust"],
                );
            }
            if let Some(exponent) = text[..end].find(['e', 'E']) {
                self.add(
                    (token.start + exponent as u32..token.start + exponent as u32 + 1).into(),
                    &["keyword.operator.exponent.rust"],
                );
                let mut mantissa = exponent + 1;
                if text
                    .as_bytes()
                    .get(mantissa)
                    .is_some_and(|byte| matches!(byte, b'+' | b'-'))
                {
                    self.add(
                        (token.start + mantissa as u32..token.start + mantissa as u32 + 1).into(),
                        &["keyword.operator.exponent.sign.rust"],
                    );
                    mantissa += 1;
                }
                self.add(
                    (token.start + mantissa as u32..token.start + end as u32).into(),
                    &["constant.numeric.decimal.exponent.mantissa.rust"],
                );
            }
        }
    }

    pub(super) fn string(&mut self, token: Token<'_>) {
        let text = token.text;
        let Some(quote) = text.find(['\'', '"']) else {
            return;
        };
        let character = text.as_bytes()[quote] == b'\'';
        let prefix = &text[..quote];
        let c_string = prefix.starts_with('c');
        let raw = !c_string && prefix.contains('r');
        let start = if c_string { quote } else { 0 };
        let terminator = prefix.bytes().filter(|&byte| byte == b'#').count();
        let end_quote = text.len().saturating_sub(terminator + 1);
        let closed =
            end_quote > quote && text.as_bytes().get(end_quote) == Some(&text.as_bytes()[quote]);
        let string_end = if c_string && closed {
            token.start + end_quote as u32 + 1
        } else {
            token.end()
        };
        if c_string {
            let end = prefix.find('#').unwrap_or(prefix.len());
            self.add(
                (token.start..token.start + end as u32).into(),
                &["variable.other.rust"],
            );
        }
        self.add(
            (token.start + start as u32..string_end).into(),
            if character {
                &["string.quoted.single.char.rust"]
            } else {
                &["string.quoted.double.rust"]
            },
        );
        if !c_string && !prefix.is_empty() {
            let end = prefix.find('#').unwrap_or(prefix.len());
            self.add(
                (token.start..token.start + end as u32).into(),
                &["string.quoted.byte.raw.rust"],
            );
            if raw {
                self.add(
                    (token.start + end as u32..token.start + quote as u32).into(),
                    &["punctuation.definition.string.raw.rust"],
                );
            }
        }
        let quote_scope: Scopes = if character {
            &["punctuation.definition.char.rust"]
        } else {
            &["punctuation.definition.string.rust"]
        };
        self.add(
            (token.start + quote as u32..token.start + quote as u32 + 1).into(),
            quote_scope,
        );
        let body_end = if closed { end_quote } else { text.len() };
        if closed {
            self.add(
                (token.start + end_quote as u32..token.start + end_quote as u32 + 1).into(),
                quote_scope,
            );
            if raw {
                self.add(
                    (token.start + end_quote as u32 + 1..token.end()).into(),
                    &["punctuation.definition.string.raw.rust"],
                );
            }
        }
        if !raw {
            self.string_contents(token, quote + 1, body_end, !character);
        }
    }

    fn string_contents(
        &mut self,
        token: Token<'_>,
        mut index: usize,
        end: usize,
        interpolation: bool,
    ) {
        let bytes = token.text.as_bytes();
        while index < end {
            if bytes[index] == b'\\'
                && index + 1 < end
                && !matches!(bytes[index + 1], b'\n' | b'\r')
            {
                let start = index;
                let escaped = token.text[index + 1..]
                    .chars()
                    .next()
                    .map_or(1, char::len_utf8);
                let mut escape_end = index + 1 + escaped;
                let mut bit = false;
                let mut unicode = false;
                if bytes[index + 1] == b'x'
                    && index + 3 < end
                    && matches!(bytes[index + 2], b'0'..=b'7')
                    && bytes[index + 3].is_ascii_hexdigit()
                {
                    escape_end = index + 4;
                    bit = true;
                } else if bytes[index + 1] == b'u' && bytes.get(index + 2) == Some(&b'{') {
                    let mut digit_end = index + 3;
                    while digit_end < end && bytes[digit_end].is_ascii_hexdigit() {
                        digit_end += 1;
                    }
                    if (4..=6).contains(&(digit_end - index - 3))
                        && bytes.get(digit_end) == Some(&b'}')
                    {
                        escape_end = digit_end + 1;
                        unicode = true;
                    }
                }
                self.add(
                    (token.start + start as u32..token.start + escape_end as u32).into(),
                    &["constant.character.escape.rust"],
                );
                self.add(
                    (token.start + start as u32..token.start + start as u32 + 1).into(),
                    &["constant.character.escape.backslash.rust"],
                );
                if bit || unicode {
                    self.add(
                        (token.start + start as u32 + 1..token.start + escape_end as u32).into(),
                        if bit {
                            &["constant.character.escape.bit.rust"]
                        } else {
                            &["constant.character.escape.unicode.rust"]
                        },
                    );
                }
                if unicode {
                    for offset in [start + 2, escape_end - 1] {
                        self.add(
                            (token.start + offset as u32..token.start + offset as u32 + 1).into(),
                            &["constant.character.escape.unicode.punctuation.rust"],
                        );
                    }
                }
                index = escape_end;
                continue;
            }
            if interpolation && bytes[index] == b'{' {
                let mut close = index + 1;
                while close < end && !matches!(bytes[close], b'{' | b'}' | b'"' | b'\r' | b'\n') {
                    close += 1;
                }
                if bytes.get(close) == Some(&b'}') {
                    self.add(
                        (token.start + index as u32..token.start + close as u32 + 1).into(),
                        &["meta.interpolation.rust"],
                    );
                    for offset in [index, close] {
                        self.add(
                            (token.start + offset as u32..token.start + offset as u32 + 1).into(),
                            &["punctuation.definition.interpolation.rust"],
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
