//! Literal structure, escapes, formatting fields, and interpolated expressions.

use std::collections::HashMap;

use ruff_python_ast::{InterpolatedElement, InterpolatedStringElement};
use ruff_text_size::{Ranged, TextRange};

use super::{Projection, Scopes, bytes, range, scopes};

pub(super) fn flags(text: &str) -> (bool, bool) {
    let quote = text.find(['\'', '"']).unwrap_or(0);
    let prefix = &text[..quote];
    let triple = text[quote..].starts_with("\"\"\"") || text[quote..].starts_with("'''");
    (prefix.contains(['r', 'R']), triple)
}

fn string_scope(raw: bool, binary: bool, triple: bool, doc: bool, regexp: bool) -> Scopes {
    match (raw, binary, triple, doc, regexp) {
        (_, _, false, _, true) => scopes!("string.regexp.quoted.single.python"),
        (_, _, true, _, true) => scopes!("string.regexp.quoted.multi.python"),
        (false, _, false, true, _) => scopes!("string.quoted.docstring.single.python"),
        (false, _, true, true, _) => scopes!("string.quoted.docstring.multi.python"),
        (true, _, false, true, _) => scopes!("string.quoted.docstring.raw.single.python"),
        (true, _, true, true, _) => scopes!("string.quoted.docstring.raw.multi.python"),
        (false, false, false, _, _) => scopes!("string.quoted.single.python"),
        (false, false, true, _, _) => scopes!("string.quoted.multi.python"),
        (true, false, false, _, _) => scopes!("string.quoted.raw.single.python"),
        (true, false, true, _, _) => scopes!("string.quoted.raw.multi.python"),
        (false, true, false, _, _) => scopes!("string.quoted.binary.single.python"),
        (false, true, true, _, _) => scopes!("string.quoted.binary.multi.python"),
        (true, true, false, _, _) => scopes!("string.quoted.raw.binary.single.python"),
        (true, true, true, _, _) => scopes!("string.quoted.raw.binary.multi.python"),
    }
}

fn interpolated_scope(raw: bool, triple: bool) -> Scopes {
    match (raw, triple) {
        (false, false) => scopes!("string.interpolated.python", "string.quoted.single.python"),
        (false, true) => scopes!("string.interpolated.python", "string.quoted.multi.python"),
        (true, false) => scopes!(
            "string.interpolated.python",
            "string.quoted.raw.single.python"
        ),
        (true, true) => scopes!(
            "string.interpolated.python",
            "string.quoted.raw.multi.python"
        ),
    }
}

impl Projection<'_> {
    pub(super) fn string(&mut self, span: TextRange, force_doc: bool) {
        let text = self.text(span);
        let Some(prefix_len) = text.find(['\'', '"']) else {
            return;
        };
        let prefix = &text[..prefix_len];
        let (raw, triple) = flags(text);
        let binary = prefix.contains(['b', 'B']);
        let start = u32::from(span.start());
        let end = u32::from(span.end());
        let quote_len = if triple { 3 } else { 1 };
        let quote = &text[prefix_len..prefix_len + quote_len];
        let closed = text.len() >= prefix_len + quote_len * 2 && text.ends_with(quote);
        let line_start = self.source[..start as usize]
            .rfind(['\r', '\n'])
            .map_or(0, |offset| offset + 1);
        let doc = force_doc
            && !binary
            && prefix.bytes().all(|byte| matches!(byte, b'r' | b'R'))
            && self.source[line_start..start as usize]
                .chars()
                .all(char::is_whitespace);
        let regexp = !doc && prefix.contains('r');
        self.layer(span, string_scope(raw, binary, triple, doc, regexp));
        if prefix_len > 0 {
            self.layer(
                range(start, start + prefix_len as u32),
                scopes!("storage.type.string.python"),
            );
        }
        self.layer(
            range(
                start + prefix_len as u32,
                start + (prefix_len + quote_len) as u32,
            ),
            scopes!("punctuation.definition.string.begin.python"),
        );
        let content_end = if closed { end - quote_len as u32 } else { end };
        let content = range(start + (prefix_len + quote_len) as u32, content_end);
        if regexp {
            self.regexp(content);
        } else {
            self.content(content, raw, !binary, doc, false, scopes!());
        }
        if closed {
            self.layer(
                range(content_end, end),
                scopes!("punctuation.definition.string.end.python"),
            );
        }
    }

    pub(super) fn fstring(&mut self, span: TextRange) -> Option<(TextRange, Scopes)> {
        let text = self.text(span);
        let prefix_len = text.find(['\'', '"'])?;
        let (raw, triple) = flags(text);
        let quote_len = if triple { 3 } else { 1 };
        let closed = text.len() >= prefix_len + quote_len * 2
            && text.ends_with(&text[prefix_len..prefix_len + quote_len]);
        let start = u32::from(span.start());
        let end = u32::from(span.end());
        self.layer(span, scopes!("meta.fstring.python"));
        let prefix_scope: Scopes = match (raw, triple) {
            (false, false) => scopes!(
                "string.interpolated.python",
                "string.quoted.single.python",
                "storage.type.string.python"
            ),
            (false, true) => scopes!(
                "string.interpolated.python",
                "string.quoted.multi.python",
                "storage.type.string.python"
            ),
            (true, false) => scopes!(
                "string.interpolated.python",
                "string.quoted.raw.single.python",
                "storage.type.string.python"
            ),
            (true, true) => scopes!(
                "string.interpolated.python",
                "string.quoted.raw.multi.python",
                "storage.type.string.python"
            ),
        };
        self.layer(range(start, start + prefix_len as u32), prefix_scope);
        let begin: Scopes = match (raw, triple) {
            (false, false) => scopes!(
                "punctuation.definition.string.begin.python",
                "string.interpolated.python",
                "string.quoted.single.python"
            ),
            (false, true) => scopes!(
                "punctuation.definition.string.begin.python",
                "string.interpolated.python",
                "string.quoted.multi.python"
            ),
            (true, false) => scopes!(
                "punctuation.definition.string.begin.python",
                "string.quoted.raw.single.python"
            ),
            (true, true) => scopes!(
                "punctuation.definition.string.begin.python",
                "string.quoted.raw.multi.python"
            ),
        };
        self.layer(
            range(
                start + prefix_len as u32,
                start + (prefix_len + quote_len) as u32,
            ),
            begin,
        );
        let finish: Scopes = match (raw, triple) {
            (false, false) => scopes!(
                "punctuation.definition.string.end.python",
                "string.interpolated.python",
                "string.quoted.single.python"
            ),
            (false, true) => scopes!(
                "punctuation.definition.string.end.python",
                "string.interpolated.python",
                "string.quoted.multi.python"
            ),
            (true, false) => scopes!(
                "punctuation.definition.string.end.python",
                "string.interpolated.python",
                "string.quoted.raw.single.python"
            ),
            (true, true) => scopes!(
                "punctuation.definition.string.end.python",
                "string.interpolated.python",
                "string.quoted.raw.multi.python"
            ),
        };
        closed.then(|| (range(end - quote_len as u32, end), finish))
    }

    pub(super) fn fstring_literal(&mut self, span: TextRange) {
        let (raw, triple) = self.fstring_context.unwrap_or_default();
        self.content(
            span,
            raw,
            true,
            false,
            true,
            interpolated_scope(raw, triple),
        );
    }

    pub(super) fn interpolation(&mut self, element: &InterpolatedElement) {
        let span = bytes(element.range());
        if self.source.as_bytes().get(span.start as usize) == Some(&b'{') {
            self.leaf(
                range(span.start, span.start + 1),
                scopes!("constant.character.format.placeholder.other.python"),
            );
        }
        if span.end > span.start && self.source.as_bytes().get(span.end as usize - 1) == Some(&b'}')
        {
            self.leaf(
                range(span.end - 1, span.end),
                scopes!("constant.character.format.placeholder.other.python"),
            );
        }
        let tail_start = u32::from(element.expression.end());
        let tail_end = span.end.saturating_sub(1).max(tail_start);
        let nested = element.format_spec.as_ref().is_some_and(|spec| {
            spec.elements
                .iter()
                .any(|element| matches!(element, InterpolatedStringElement::Interpolation(_)))
        });
        let first = self.index.at(element.expression.end());
        let limit = element
            .format_spec
            .as_ref()
            .map_or(tail_end, |spec| u32::from(spec.start()));
        for token in &self.index.tokens[first..] {
            if u32::from(token.start()) >= if nested { limit } else { tail_end } {
                break;
            }
            self.leaves.insert(token.range(), scopes!());
        }
        if tail_start < tail_end {
            let tail = &self.source[tail_start as usize..tail_end as usize];
            if let Some(offset) = tail.find(['!', ':', '=']) {
                let start = tail_start + offset as u32;
                let end = if nested {
                    tail.find(':')
                        .map_or(tail_end, |offset| tail_start + offset as u32 + 1)
                } else {
                    tail_end
                };
                self.layer(range(start, end), scopes!("storage.type.format.python"));
            }
        }
    }

    pub(super) fn format_literal(&mut self, span: TextRange) {
        let bounds = bytes(span);
        let source = self.source;
        let text = &source[bounds.start as usize..bounds.end as usize];
        let mut cursor = 0;
        while cursor < text.len() {
            let byte = text.as_bytes()[cursor];
            let start = cursor;
            if byte == b'.'
                && text
                    .as_bytes()
                    .get(cursor + 1)
                    .is_some_and(u8::is_ascii_digit)
            {
                cursor += 1;
                while text.as_bytes().get(cursor).is_some_and(u8::is_ascii_digit) {
                    cursor += 1;
                }
            } else if byte.is_ascii_alphanumeric() || b",#-+ <>=^%".contains(&byte) {
                cursor += 1;
            } else {
                cursor += text[cursor..].chars().next().map_or(1, char::len_utf8);
                continue;
            }
            self.layer(
                range(bounds.start + start as u32, bounds.start + cursor as u32),
                scopes!("storage.type.format.python"),
            );
        }
    }

    fn content(
        &mut self,
        span: TextRange,
        raw: bool,
        unicode: bool,
        doc: bool,
        fstring: bool,
        plain: Scopes,
    ) {
        const BRACE_FIELD: Scopes = scopes!(
            "meta.format.brace.python",
            "constant.character.format.placeholder.other.python",
        );
        let bounds = bytes(span);
        let source = self.source;
        let text = &source[bounds.start as usize..bounds.end as usize];
        let fields = brace_pairs(text.as_bytes());
        let mut cursor = 0;
        let mut start = 0;
        while cursor < text.len() {
            let tail = &text.as_bytes()[cursor..];
            let mut scopes: Scopes = scopes!();
            let mut length = 0;
            if !raw && tail[0] == b'\\' {
                length = escape(tail, unicode);
                if length > 0 {
                    scopes = scopes!("constant.character.escape.python");
                }
            }
            if fstring && (tail.starts_with(b"{{") || tail.starts_with(b"}}")) {
                length = 2;
                scopes = scopes!("constant.character.escape.python");
            }
            if !doc && !fstring && tail[0] == b'%' {
                length = percent(tail);
                if length > 0 {
                    scopes = scopes!(
                        "meta.format.percent.python",
                        "constant.character.format.placeholder.other.python"
                    );
                }
            }
            if !doc && !fstring && tail[0] == b'{' {
                length = if tail.starts_with(b"{{") {
                    2
                } else {
                    fields.get(&cursor).map_or(0, |end| end - cursor + 1)
                };
                if length > 0 {
                    scopes = BRACE_FIELD;
                }
            }
            if !doc && !fstring && tail.starts_with(b"}}") {
                length = 2;
                scopes = BRACE_FIELD;
            }
            if length == 0 {
                cursor += text[cursor..].chars().next().map_or(1, char::len_utf8);
                continue;
            }
            self.layer(
                range(bounds.start + start as u32, bounds.start + cursor as u32),
                plain,
            );
            self.layer(
                range(
                    bounds.start + cursor as u32,
                    bounds.start + (cursor + length) as u32,
                ),
                scopes,
            );
            if scopes == BRACE_FIELD {
                let field = &text[cursor..cursor + length];
                self.format_field(bounds.start + cursor as u32, field);
            }
            cursor += length;
            start = cursor;
        }
        self.layer(range(bounds.start + start as u32, bounds.end), plain);
    }

    fn format_field(&mut self, start: u32, field: &str) {
        if field.starts_with("{{") || field.starts_with("}}") {
            return;
        }
        // Separators inside an indexed field name belong to the key. A
        // conversion is exactly !r, !s, or !a, followed by a specifier or }.
        let mut brackets = 0usize;
        for (offset, byte) in field.bytes().enumerate() {
            match byte {
                b'[' => brackets += 1,
                b']' => brackets = brackets.saturating_sub(1),
                b'!' if brackets == 0
                    && matches!(
                        &field.as_bytes()[offset..],
                        [b'!', b'r' | b's' | b'a', b':' | b'}', ..]
                    ) =>
                {
                    self.layer(
                        range(start + offset as u32, start + offset as u32 + 2),
                        scopes!("storage.type.format.python"),
                    );
                }
                b':' if brackets == 0 => {
                    self.layer(
                        range(start + offset as u32, start + field.len() as u32 - 1),
                        scopes!("storage.type.format.python"),
                    );
                    break;
                }
                _ => {}
            }
        }
    }

    fn regexp(&mut self, span: TextRange) {
        let bounds = bytes(span);
        let source = self.source;
        let text = &source[bounds.start as usize..bounds.end as usize];
        let fields = brace_pairs(text.as_bytes());
        let sets = set_pairs(text.as_bytes());
        let mut cursor = 0;
        let mut groups = Vec::new();
        while cursor < text.len() {
            let tail = &text.as_bytes()[cursor..];
            let start = cursor;
            let scopes: Scopes = match tail {
                [b'[', ..] => {
                    if let Some(&end) = sets.get(&cursor) {
                        let end = end - cursor;
                        self.layer(
                            range(
                                bounds.start + cursor as u32,
                                bounds.start + (cursor + end + 1) as u32,
                            ),
                            scopes!("meta.character.set.regexp"),
                        );
                        self.layer(
                            range(
                                bounds.start + cursor as u32,
                                bounds.start + cursor as u32 + 1,
                            ),
                            scopes!(
                                "punctuation.character.set.begin.regexp",
                                "constant.other.set.regexp"
                            ),
                        );
                        self.layer(
                            range(
                                bounds.start + cursor as u32 + 1,
                                bounds.start + (cursor + end) as u32,
                            ),
                            scopes!("constant.character.set.regexp"),
                        );
                        self.layer(
                            range(
                                bounds.start + (cursor + end) as u32,
                                bounds.start + (cursor + end + 1) as u32,
                            ),
                            scopes!(
                                "punctuation.character.set.end.regexp",
                                "constant.other.set.regexp"
                            ),
                        );
                        cursor += end + 1;
                        continue;
                    }
                    cursor += 1;
                    scopes!()
                }
                [b'(', b'?', b':', ..] => {
                    cursor += 3;
                    groups.push(true);
                    scopes!(
                        "support.other.parenthesis.regexp",
                        "punctuation.parenthesis.non-capturing.begin.regexp"
                    )
                }
                [b'(', ..] => {
                    cursor += 1;
                    groups.push(false);
                    scopes!(
                        "support.other.parenthesis.regexp",
                        "punctuation.parenthesis.begin.regexp"
                    )
                }
                [b')', ..] => {
                    cursor += 1;
                    if groups.pop().unwrap_or(false) {
                        scopes!(
                            "support.other.parenthesis.regexp",
                            "punctuation.parenthesis.non-capturing.end.regexp"
                        )
                    } else {
                        scopes!(
                            "support.other.parenthesis.regexp",
                            "punctuation.parenthesis.end.regexp"
                        )
                    }
                }
                [
                    b'\\',
                    b'd' | b'D' | b's' | b'S' | b'w' | b'W' | b'b' | b'B' | b'A' | b'Z',
                    ..,
                ] => {
                    cursor += 2;
                    scopes!("support.other.escape.special.regexp")
                }
                [b'\\', _, ..] => {
                    cursor += 1 + text[cursor + 1..].chars().next().map_or(1, char::len_utf8);
                    scopes!("constant.character.escape.regexp")
                }
                [b'+' | b'*' | b'?', ..] => {
                    cursor += 1;
                    scopes!("keyword.operator.quantifier.regexp")
                }
                [b'{', ..] => {
                    if let Some(&end) = fields.get(&cursor) {
                        let content = &text.as_bytes()[cursor + 1..end];
                        if !content.is_empty()
                            && content
                                .iter()
                                .all(|byte| byte.is_ascii_digit() || *byte == b',')
                        {
                            cursor = end + 1;
                            scopes!("keyword.operator.quantifier.regexp")
                        } else {
                            cursor += 1;
                            scopes!()
                        }
                    } else {
                        cursor += 1;
                        scopes!()
                    }
                }
                [b'.', ..] => {
                    cursor += 1;
                    scopes!("support.other.any.regexp")
                }
                [b'^', ..] => {
                    cursor += 1;
                    scopes!("support.other.match.begin.regexp")
                }
                [b'$', ..] => {
                    cursor += 1;
                    scopes!("support.other.match.end.regexp")
                }
                [b'|', ..] => {
                    cursor += 1;
                    scopes!("keyword.operator.disjunction.regexp")
                }
                _ => {
                    cursor += text[cursor..].chars().next().map_or(1, char::len_utf8);
                    scopes!()
                }
            };
            self.layer(
                range(bounds.start + start as u32, bounds.start + cursor as u32),
                scopes,
            );
        }
    }
}

fn escape(bytes: &[u8], unicode: bool) -> usize {
    match bytes {
        [
            b'\\',
            b'\\' | b'\'' | b'"' | b'a' | b'b' | b'f' | b'n' | b'r' | b't' | b'v',
            ..,
        ] => 2,
        [b'\\', b'0'..=b'7', tail @ ..] => {
            2 + tail
                .iter()
                .take(2)
                .take_while(|byte| matches!(byte, b'0'..=b'7'))
                .count()
        }
        [b'\\', b'x', tail @ ..] if hex(tail, 2) => 4,
        [b'\\', b'u', tail @ ..] if unicode && hex(tail, 4) => 6,
        [b'\\', b'U', tail @ ..] if unicode && hex(tail, 8) => 10,
        [b'\\', b'N', b'{', tail @ ..] if unicode => {
            let end = tail.iter().position(|byte| {
                !byte.is_ascii_alphanumeric() && !byte.is_ascii_whitespace() && *byte != b'_'
            });
            end.filter(|&end| tail[end] == b'}')
                .map_or(0, |end| end + 4)
        }
        _ => 0,
    }
}

fn hex(bytes: &[u8], length: usize) -> bool {
    bytes
        .get(..length)
        .is_some_and(|digits| digits.iter().all(u8::is_ascii_hexdigit))
}

fn percent(bytes: &[u8]) -> usize {
    let mut cursor = 1;
    if bytes.get(cursor) == Some(&b'(') {
        cursor += 1;
        while bytes.get(cursor).is_some_and(|byte| {
            byte.is_ascii_alphanumeric()
                || byte.is_ascii_whitespace()
                || *byte == b'_'
                || !byte.is_ascii()
        }) {
            cursor += 1;
        }
        if bytes.get(cursor) != Some(&b')') {
            return 0;
        }
        cursor += 1;
    }
    while bytes
        .get(cursor)
        .is_some_and(|byte| b"-+#0 .0123456789*hlL".contains(byte))
    {
        cursor += 1;
    }
    if bytes
        .get(cursor)
        .is_some_and(|byte| b"diouxXeEfFgGcrsab%".contains(byte))
    {
        cursor + 1
    } else {
        0
    }
}

fn brace_pairs(bytes: &[u8]) -> HashMap<usize, usize> {
    let mut stack = Vec::new();
    let mut pairs = HashMap::new();
    for (index, &byte) in bytes.iter().enumerate() {
        match byte {
            b'{' => stack.push(index),
            b'}' => {
                if let Some(start) = stack.pop() {
                    pairs.insert(start, index);
                }
            }
            b'\r' | b'\n' | b'\'' | b'"' => stack.clear(),
            _ => {}
        }
    }
    pairs
}

fn set_pairs(bytes: &[u8]) -> HashMap<usize, usize> {
    let mut open = None;
    let mut escaped = false;
    let mut pairs = HashMap::new();
    for (index, &byte) in bytes.iter().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        match byte {
            b'\\' => escaped = true,
            b'[' if open.is_none() => open = Some(index),
            b']' => {
                if let Some(start) = open.take() {
                    pairs.insert(start, index);
                }
            }
            _ => {}
        }
    }
    pairs
}
