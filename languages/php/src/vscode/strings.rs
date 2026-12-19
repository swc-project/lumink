use super::{Collector, range};
use lumink_core::ByteRange;
use mago_span::HasSpan;
use mago_syntax::cst::{DocumentKind, DocumentString};

impl Collector<'_> {
    pub(super) fn string(&mut self, span: ByteRange) {
        if span.start == span.end {
            return;
        }
        let text = &self.source[span.start as usize..span.end as usize];
        let quote = text.as_bytes().first().copied();
        let scope = match quote {
            Some(b'\'') => &["string.quoted.single.php"][..],
            Some(b'`') => &["string.interpolated.php"][..],
            _ => &["string.quoted.double.php"][..],
        };
        self.layer(span, scope);
        self.layer(
            (span.start..span.start + 1).into(),
            &["punctuation.definition.string.begin.php"],
        );
        if span.end > span.start + 1 && text.as_bytes().last().copied() == quote {
            self.after_prefix(
                (span.end - 1..span.end).into(),
                &["punctuation.definition.string.end.php"],
            );
        }
    }
    pub(super) fn escapes(&mut self, span: ByteRange, quote: Quote) {
        if matches!(quote, Quote::None) {
            return;
        }
        let text = &self.source.as_bytes()[span.start as usize..span.end as usize];
        let mut offset = 0;
        while offset + 1 < text.len() {
            if text[offset] != b'\\' {
                offset += 1;
                continue;
            }
            let escaped = text[offset + 1];
            let mut end = offset + 2;
            let scope: super::Scopes = match (quote, escaped) {
                (Quote::Double, b'0'..=b'7') => {
                    while end < text.len() && end < offset + 4 && matches!(text[end], b'0'..=b'7') {
                        end += 1;
                    }
                    &["constant.character.escape.octal.php"]
                }
                (Quote::Double, b'x') => {
                    while end < text.len() && end < offset + 4 && text[end].is_ascii_hexdigit() {
                        end += 1;
                    }
                    if end > offset + 2 {
                        &["constant.character.escape.hex.php"]
                    } else {
                        &[]
                    }
                }
                (Quote::Double, b'u') if text.get(end) == Some(&b'{') => {
                    let digits = end + 1;
                    end = digits;
                    while text.get(end).is_some_and(u8::is_ascii_hexdigit) {
                        end += 1;
                    }
                    if end > digits && text.get(end) == Some(&b'}') {
                        end += 1;
                        &["constant.character.escape.unicode.php"]
                    } else {
                        &[]
                    }
                }
                (Quote::Single, b'\\' | b'\'')
                | (Quote::Shell, b'`')
                | (Quote::Double, b'\\' | b'"' | b'$' | b'n' | b'r' | b't' | b'e' | b'v' | b'f') => {
                    &["constant.character.escape.php"]
                }
                _ => &[],
            };
            self.layer(
                (span.start + offset as u32..span.start + end as u32).into(),
                scope,
            );
            offset = end;
        }
    }
    pub(super) fn document_string(&mut self, node: &DocumentString<'_>) {
        let span = range(node.span());
        let nowdoc = matches!(node.kind, DocumentKind::Nowdoc);
        self.layer(
            span,
            if nowdoc {
                &["string.unquoted.nowdoc.php"]
            } else {
                &["string.unquoted.heredoc.php"]
            },
        );
        self.layer(
            (node.open.start.offset..(node.open.start.offset + 3).min(node.open.end.offset)).into(),
            &["punctuation.definition.string.php"],
        );
        let scope: super::Scopes = if nowdoc {
            &["keyword.operator.nowdoc.php"]
        } else {
            &["keyword.operator.heredoc.php"]
        };
        let opening =
            &self.source.as_bytes()[node.open.start.offset as usize..node.open.end.offset as usize];
        if let Some(offset) = opening
            .windows(node.label.len().max(1))
            .position(|part| part == node.label)
        {
            let start = node.open.start.offset + offset as u32;
            self.layer(
                ByteRange {
                    start,
                    end: start + node.label.len() as u32,
                },
                scope,
            );
        }
        if !node.label.is_empty()
            && node.close.end.offset - node.close.start.offset >= node.label.len() as u32
        {
            self.after_prefix(
                (node.close.end.offset - node.label.len() as u32..node.close.end.offset).into(),
                scope,
            );
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Quote {
    None,
    Single,
    Double,
    Shell,
}

impl super::Plan<'_> {
    pub(super) fn comment(&mut self, span: ByteRange, text: &[u8]) {
        let doc = text.starts_with(b"/**") && text.get(3).is_some_and(u8::is_ascii_whitespace);
        let block = text.starts_with(b"/*");
        if !block {
            let preceding = &self.source[..span.start as usize];
            let start = preceding.rfind(['\r', '\n']).map_or(0, |i| i + 1);
            if preceding[start..]
                .bytes()
                .all(|b| matches!(b, b' ' | b'\t'))
            {
                self.layer(
                    (start as u32..span.start).into(),
                    &["punctuation.whitespace.comment.leading.php"],
                );
            }
        }
        self.layer(
            span,
            if doc {
                &["comment.block.documentation.phpdoc.php"]
            } else if block {
                &["comment.block.php"]
            } else if text.starts_with(b"#") {
                &["comment.line.number-sign.php"]
            } else {
                &["comment.line.double-slash.php"]
            },
        );
        self.layer(
            ByteRange {
                start: span.start,
                end: (span.start
                    + if doc {
                        3
                    } else if block || text.starts_with(b"//") {
                        2
                    } else {
                        1
                    })
                .min(span.end),
            },
            &["punctuation.definition.comment.php"],
        );
        if block && text.ends_with(b"*/") {
            self.layer(
                (span.end - 2..span.end).into(),
                &["punctuation.definition.comment.php"],
            );
        }
    }
}
