use swc_next_ecma_ast::Span;

use super::{Collector, Scopes, scopes};

impl Collector<'_, '_> {
    pub(super) fn regexp(&mut self, span: Span) {
        let source = self.ast.source();
        let start = self.indentation(span.start);
        let prefix = &source[..start as usize];
        let leading = prefix.ends_with(['=', '(', ':', ',', '[', '?', '+', '!'])
            || ["return", "case", "=>", "&&", "||", "*/"]
                .iter()
                .any(|s| prefix.ends_with(s));
        let start = if leading { start } else { span.start };
        self.plan
            .add(Span::new(start, span.end), scopes!("string.regexp.ts"));
        let text = &source[span.start as usize..span.end as usize];
        let Some((pattern, flags)) = text.strip_prefix('/').and_then(|s| s.rsplit_once('/')) else {
            return;
        };
        let end = span.end - flags.len() as u32;
        self.plan.add(
            Span::new(span.start, span.start + 1),
            scopes!("punctuation.definition.string.begin.ts"),
        );
        let mut pattern = Pattern {
            text: pattern,
            pos: span.start + 1,
            layers: Vec::new(),
        };
        pattern.scan();
        for (range, scope) in pattern.layers {
            self.plan.add(range, scope);
        }
        self.plan.add(
            Span::new(end - 1, end),
            scopes!("punctuation.definition.string.end.ts"),
        );
        self.plan
            .add(Span::new(end, span.end), scopes!("keyword.other.ts"));
    }
}

// Fill in closing offsets as each group ends, retaining outer-before-inner
// scope order without recursion or rescanning the contents of nested groups.
struct Pattern<'a> {
    text: &'a str,
    pos: u32,
    layers: Vec<(Span, Scopes)>,
}

impl Pattern<'_> {
    fn layer(&mut self, len: usize, scope: Scopes) {
        self.layers
            .push((Span::new(self.pos, self.pos + len as u32), scope));
    }

    fn advance(&mut self, len: usize) {
        self.pos += len as u32;
        self.text = &self.text[len..];
    }

    fn take(&mut self, len: usize, scope: Scopes) {
        self.layer(len, scope);
        self.advance(len);
    }

    fn scan(&mut self) {
        let mut groups = Vec::new();
        let paren = scopes!("punctuation.definition.group.regexp");
        let anchor = scopes!("keyword.control.anchor.regexp");
        let repeat = scopes!("keyword.operator.quantifier.regexp");
        while let Some(c) = self.text.chars().next() {
            match c {
                '(' => {
                    groups.push(self.layers.len());
                    let assertion = match self.text.as_bytes() {
                        [_, b'?', b'=', ..] => {
                            Some((2, scopes!("meta.assertion.look-ahead.regexp")))
                        }
                        [_, b'?', b'!', ..] => {
                            Some((2, scopes!("meta.assertion.negative-look-ahead.regexp")))
                        }
                        [_, b'?', b'<', b'=', ..] => {
                            Some((3, scopes!("meta.assertion.look-behind.regexp")))
                        }
                        [_, b'?', b'<', b'!', ..] => {
                            Some((3, scopes!("meta.assertion.negative-look-behind.regexp")))
                        }
                        _ => None,
                    };
                    if let Some((n, kind)) = assertion {
                        self.layer(self.text.len(), scopes!("meta.group.assertion.regexp"));
                        self.take(1, paren);
                        self.layer(n, scopes!("punctuation.definition.group.assertion.regexp"));
                        self.take(n, kind);
                    } else {
                        self.layer(self.text.len(), scopes!("meta.group.regexp"));
                        self.take(1, paren);
                        if self.text.starts_with("?:") {
                            self.take(
                                2,
                                scopes!(
                                    "punctuation.definition.group.regexp",
                                    "punctuation.definition.group.no-capture.regexp"
                                ),
                            );
                        }
                    }
                }
                ')' => {
                    self.take(1, paren);
                    if let Some(group) = groups.pop() {
                        self.layers[group].0.end = self.pos;
                    }
                }
                '[' => self.class(),
                '^' | '$' => self.take(1, anchor),
                '.' => self.take(1, scopes!("constant.other.character-class.regexp")),
                '?' | '+' | '*' => self.take(1, repeat),
                '{' => {
                    let n = self.text[1..]
                        .bytes()
                        .take_while(|b| b.is_ascii_digit() || *b == b',')
                        .count();
                    if n > 0 && self.text[1 + n..].starts_with('}') {
                        self.take(n + 2, repeat);
                    } else {
                        self.advance(1);
                    }
                }
                '|' => self.take(1, scopes!("keyword.operator.or.regexp")),
                '\\' if matches!(self.text.as_bytes().get(1), Some(b'b' | b'B')) => {
                    self.take(2, anchor)
                }
                '\\' if matches!(self.text.as_bytes().get(1), Some(b'1'..=b'9')) => {
                    let n = self.text[1..]
                        .bytes()
                        .take_while(u8::is_ascii_digit)
                        .count();
                    self.take(n + 1, scopes!("keyword.other.back-reference.regexp"));
                }
                '\\' => self.atom(),
                _ => self.advance(c.len_utf8()),
            }
        }
    }

    fn class(&mut self) {
        let index = self.layers.len();
        self.layer(
            self.text.len(),
            scopes!("constant.other.character-class.set.regexp"),
        );
        let bracket = scopes!("punctuation.definition.character-class.regexp");
        self.take(1, bracket);
        if self.text.starts_with('^') {
            self.take(1, scopes!("keyword.operator.negation.regexp"));
        }
        while !self.text.is_empty() && !self.text.starts_with(']') {
            let (len, _) = atom(self.text);
            if let Some(right) = self.text[len..].strip_prefix('-')
                && !right.is_empty()
                && !right.starts_with(']')
            {
                self.layer(
                    len + 1 + atom(right).0,
                    scopes!("constant.other.character-class.range.regexp"),
                );
                self.atom();
                self.advance(1);
                self.atom();
            } else {
                self.atom();
            }
        }
        if !self.text.is_empty() {
            self.take(1, bracket);
        }
        self.layers[index].0.end = self.pos;
    }

    fn atom(&mut self) {
        let (len, scope) = atom(self.text);
        if let Some(scope) = scope {
            self.layer(len, scope);
        }
        self.advance(len);
    }
}

fn atom(text: &str) -> (usize, Option<Scopes>) {
    let first = text.chars().next().unwrap();
    if first != '\\' || text.len() == 1 {
        return (first.len_utf8(), None);
    }
    let numeric = scopes!("constant.character.numeric.regexp");
    let escaped = text[1..].chars().next().unwrap();
    let (width, scope) = match escaped {
        'x' if text
            .get(2..4)
            .is_some_and(|digits| digits.bytes().all(|b| b.is_ascii_hexdigit())) =>
        {
            (4, numeric)
        }
        'u' if text
            .get(2..6)
            .is_some_and(|digits| digits.bytes().all(|b| b.is_ascii_hexdigit())) =>
        {
            (6, numeric)
        }
        '0'..='7'
            if text
                .get(1..4)
                .is_some_and(|digits| digits.bytes().all(|b| matches!(b, b'0'..=b'7'))) =>
        {
            (4, numeric)
        }
        'c' if text.as_bytes().get(2).is_some_and(u8::is_ascii_uppercase) => {
            (3, scopes!("constant.character.control.regexp"))
        }
        'w' | 'W' | 's' | 'S' | 'd' | 'D' | 't' | 'r' | 'n' | 'v' | 'f' => {
            (2, scopes!("constant.other.character-class.regexp"))
        }
        _ => (
            escaped.len_utf8() + 1,
            scopes!("constant.character.escape.backslash.regexp"),
        ),
    };
    (width, Some(scope))
}
