use super::{Collector, range, scopes};
use crate::phpdoc;
use crate::strings::{Escape, Quote, escapes};
use lumink_core::{ByteRange, SyntaxMode};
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
            Some(b'\'') => scopes!("string.quoted.single.php"),
            Some(b'`') => scopes!("string.interpolated.php"),
            _ => scopes!("string.quoted.double.php"),
        };
        self.layer(span, scope);
        self.layer(
            (span.start..span.start + 1).into(),
            scopes!("punctuation.definition.string.begin.php"),
        );
        if span.end > span.start + 1 && text.as_bytes().last().copied() == quote {
            self.after_prefix(
                (span.end - 1..span.end).into(),
                scopes!("punctuation.definition.string.end.php"),
            );
        }
    }
    pub(super) fn escapes(&mut self, span: ByteRange, quote: Quote) {
        let text = &self.source.as_bytes()[span.start as usize..span.end as usize];
        escapes(text, quote, |offset, end, kind| {
            self.layer(
                (span.start + offset as u32..span.start + end as u32).into(),
                escape_scope(kind),
            );
        });
    }
    pub(super) fn document_string(&mut self, node: &DocumentString<'_>) {
        let span = range(node.span());
        let nowdoc = matches!(node.kind, DocumentKind::Nowdoc);
        self.layer(
            span,
            if nowdoc {
                scopes!("string.unquoted.nowdoc.php")
            } else {
                scopes!("string.unquoted.heredoc.php")
            },
        );
        self.layer(
            (node.open.start.offset..(node.open.start.offset + 3).min(node.open.end.offset)).into(),
            scopes!("punctuation.definition.string.php"),
        );
        let scope: super::Scopes = if nowdoc {
            scopes!("keyword.operator.nowdoc.php")
        } else {
            scopes!("keyword.operator.heredoc.php")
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
                    scopes!("punctuation.whitespace.comment.leading.php"),
                );
            }
        }
        self.layer(
            span,
            if doc {
                scopes!("comment.block.documentation.phpdoc.php")
            } else if block {
                scopes!("comment.block.php")
            } else if text.starts_with(b"#") {
                scopes!("comment.line.number-sign.php")
            } else {
                scopes!("comment.line.double-slash.php")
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
            scopes!("punctuation.definition.comment.php"),
        );
        if doc {
            phpdoc::visit_tags(span.start, text, SyntaxMode::Vscode, |tag| {
                // No CST contexts start inside a comment.
                self.layers
                    .push((tag.name.range(), scopes!("keyword.other.phpdoc.php")));
                if tag.typed {
                    self.doc_type(tag);
                }
            });
        }
        if block && text.ends_with(b"*/") {
            self.layer(
                (span.end - 2..span.end).into(),
                scopes!("punctuation.definition.comment.php"),
            );
        }
    }

    fn doc_type(&mut self, mut tag: phpdoc::Tag<'_>) {
        let parent = self.layers.len();
        self.layers
            .push((tag.tail.range(), scopes!("meta.other.type.phpdoc.php")));
        // The grammar matches Name[] before a plain union. After a union
        // has consumed its names, a trailing [] has no array scope.
        let mut name = false;
        let mut union = false;
        let mut array = false;
        tag.visit_type(SyntaxMode::Vscode, |token, tail| {
            let suffix = array;
            array = token.text == b")" || token.is_name() && !union;
            union = token.text == b"?" || name && matches!(token.text, b"|" | b"&");
            name = token.is_name();
            let scope = match token.text {
                b"(" => scopes!("punctuation.definition.type.begin.bracket.round.phpdoc.php"),
                b")" => scopes!("punctuation.definition.type.end.bracket.round.phpdoc.php"),
                b"[]" if suffix => scopes!("keyword.other.array.phpdoc.php"),
                b"?" if tail
                    .first()
                    .is_some_and(|&b| phpdoc::identifier(b) || b == b'\\') =>
                {
                    scopes!("keyword.operator.nullable-type.php")
                }
                b"|" | b"&" => scopes!("punctuation.separator.delimiter.php"),
                b"string" | b"integer" | b"int" | b"boolean" | b"bool" | b"float" | b"double"
                | b"object" | b"mixed" | b"array" | b"resource" | b"void" | b"null"
                | b"callback" | b"false" | b"true" | b"self" | b"static" => {
                    scopes!("keyword.other.type.php")
                }
                _ if name => {
                    let name = token.text.strip_prefix(b"\\").unwrap_or(token.text);
                    let terminal =
                        super::builtins::class(name).unwrap_or(scopes!("support.class.php"));
                    super::name_layers(token.range(), token.text, terminal, true, |span, scope| {
                        self.layers.push((span, scope))
                    });
                    return;
                }
                _ => return,
            };
            self.layers.push((token.range(), scope));
        });
        self.layers[parent].0.end = tag.tail.range().start;
    }
}

pub(super) fn escape_scope(kind: Escape) -> super::Scopes {
    match kind {
        Escape::Simple => scopes!("constant.character.escape.php"),
        Escape::Octal => scopes!("constant.character.escape.octal.php"),
        Escape::Hex => scopes!("constant.character.escape.hex.php"),
        Escape::Unicode => scopes!("constant.character.escape.unicode.php"),
    }
}
