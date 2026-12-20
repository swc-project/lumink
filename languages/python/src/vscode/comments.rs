//! Comment directives and type-hint syntax.

use super::{Projection, Scopes, range, scopes};
use ruff_text_size::{TextRange, TextSize};

impl Projection<'_> {
    pub(super) fn comment(&mut self, span: TextRange) {
        let mut start = span.start();
        while start < span.end() {
            let remaining = TextRange::new(start, span.end());
            match self.typehint_comment(remaining) {
                Some(end) => start = end,
                None => {
                    self.ordinary_comment(remaining);
                    break;
                }
            }
        }
    }

    pub(super) fn ordinary_comment(&mut self, span: TextRange) {
        self.layer(span, scopes!("comment.line.number-sign.python"));
        self.layer(
            TextRange::new(span.start(), span.start() + TextSize::new(1)),
            scopes!("punctuation.definition.comment.python"),
        );
        let base = u32::from(span.start());
        let text = &self.source[base as usize..u32::from(span.end()) as usize];
        let mut start = 0;
        for (end, c) in text.char_indices().chain([(text.len(), ' ')]) {
            if c.is_alphanumeric() || c == '_' {
                continue;
            }
            let word = &text[start..end];
            if matches!(word, "NOTE" | "XXX" | "HACK" | "FIXME" | "BUG" | "TODO") {
                self.layer(
                    range(base + start as u32, base + end as u32),
                    scopes!("keyword.codetag.notation.python"),
                );
            }
            start = end + c.len_utf8();
        }
    }

    pub(super) fn typehint_comment(&mut self, span: TextRange) -> Option<TextSize> {
        let source = self.source;
        let start = u32::from(span.start());
        let text = &source[start as usize..u32::from(span.end()) as usize];
        let directive = text[1..].trim_start();
        let content = directive.strip_prefix("type:")?;
        let content = content.trim_start();
        if content.is_empty() || content.starts_with('#') {
            return None;
        }
        let content_start = text.len() - content.len();
        let directive_start = content_start - (directive.len() - content.len());
        let end = text[content_start..]
            .find('#')
            .map_or(text.len(), |offset| content_start + offset);
        self.layer(
            range(start, start + end as u32),
            scopes!(
                "comment.line.number-sign.python",
                "meta.typehint.comment.python"
            ),
        );
        self.layer(
            range(
                start + directive_start as u32,
                start + directive_start as u32 + 5,
            ),
            scopes!("comment.typehint.directive.notation.python"),
        );
        let mut cursor = content_start;
        while cursor < end {
            let first = text[cursor..].chars().next().unwrap_or(' ');
            let begin = cursor;
            let scopes: Scopes = if first.is_alphabetic() || first == '_' {
                cursor += first.len_utf8();
                while cursor < end {
                    let next = text[cursor..].chars().next().unwrap_or(' ');
                    if !next.is_alphanumeric() && next != '_' {
                        break;
                    }
                    cursor += next.len_utf8();
                }
                let word = &text[begin..cursor];
                if begin == content_start && word == "ignore" && text[cursor..end].trim().is_empty()
                {
                    scopes!("comment.typehint.ignore.notation.python")
                } else if !text[..begin].ends_with('.')
                    && matches!(
                        word,
                        "bool"
                            | "bytes"
                            | "float"
                            | "int"
                            | "object"
                            | "str"
                            | "List"
                            | "Dict"
                            | "Iterable"
                            | "Sequence"
                            | "Set"
                            | "FrozenSet"
                            | "Callable"
                            | "Union"
                            | "Tuple"
                            | "Any"
                            | "None"
                    )
                {
                    scopes!("comment.typehint.type.notation.python")
                } else {
                    scopes!("comment.typehint.variable.notation.python")
                }
            } else if text[cursor..].starts_with("->") {
                cursor += 2;
                scopes!("comment.typehint.punctuation.notation.python")
            } else if "[](),.=*".contains(first) {
                cursor += 1;
                scopes!("comment.typehint.punctuation.notation.python")
            } else {
                cursor += first.len_utf8();
                scopes!()
            };
            self.layer(range(start + begin as u32, start + cursor as u32), scopes);
        }
        Some(TextSize::new(start + end as u32))
    }
}
