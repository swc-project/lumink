//! Both projections nest escapes and interpolation inside the original string.
//! The parser emits only string fragments, in source order.

// Key each projection by the scanner's token tag. Unlisted tokens
// share the fallback, and context-sensitive cases can opt out.
macro_rules! token_table {
    ($default:expr; $($($token:ident)|+ => $value:expr,)+) => {{
        let mut table = [$default; u8::MAX as usize + 1];
        $($(table[crate::parser::TokenKind::$token as usize] = $value;)+)+
        table
    }};
}

mod vscode;
mod zed;

use crate::parser::{Comment, Event, EventKind, Sink, Span, TokenKind};

pub(super) use vscode::Vscode;
pub(super) use zed::{CAPTURES, Zed};

pub(super) trait Projection {
    fn reserve(&mut self, tokens: usize);
    fn buffered(&self, in_string: bool) -> bool {
        in_string
    }
    fn simple(&mut self, token: TokenKind, span: Span, assigned: Option<EventKind>) -> bool;
    fn comment(&mut self, comment: Comment);
    fn leaf(&mut self, kind: EventKind, span: Span, token: TokenKind, embedded: bool);
    fn string(&mut self, span: Span) -> usize;
    fn interpolation(&mut self, span: Span) -> usize;
    fn end(&mut self, index: usize, end: u32);
    fn shorthand(&mut self, span: Span);
}

pub(super) struct Syntax<'a, P> {
    source: &'a str,
    projection: P,
    string: Option<usize>,
    expressions: Vec<(usize, usize)>,
    shorthand: Option<usize>,
    last: u32,
}

impl<'a, P: Projection> Syntax<'a, P> {
    pub(super) fn new(source: &'a str, projection: P) -> Self {
        Self {
            source,
            projection,
            string: None,
            expressions: Vec::new(),
            shorthand: None,
            last: 0,
        }
    }

    pub(super) fn finish(mut self) -> P {
        self.end_string();
        while let Some((string, expression)) = self.expressions.pop() {
            self.projection.end(expression, self.last);
            self.projection.end(string, self.last);
        }
        self.projection
    }

    fn end_string(&mut self) {
        if let Some(index) = self.string.take() {
            if let Some(short) = self.shorthand.take() {
                self.projection.end(short, self.last);
            }
            self.projection.end(index, self.last);
        }
    }

    fn end_expression(&mut self, end: u32) {
        if let Some((string, expression)) = self.expressions.pop() {
            self.projection.end(expression, end);
            self.string = Some(string);
        }
    }

    #[inline(never)]
    fn project(&mut self, token: TokenKind, span: Span, assigned: Option<EventKind>) {
        let kind = token.event(span, assigned).kind;
        if self.string.is_some() || matches!(kind, EventKind::String | EventKind::Interpolation) {
            return self.string_event(kind, span, token);
        }
        self.last = span.end;
        self.projection
            .leaf(kind, span, token, !self.expressions.is_empty());
    }

    #[inline(never)]
    fn string_event(&mut self, kind: EventKind, span: Span, token: TokenKind) {
        let bytes = self.source.as_bytes();
        if let Some(index) = self.shorthand.take() {
            if self.last == span.start && matches!(kind, EventKind::Name(_) | EventKind::Keyword) {
                self.projection.shorthand(span);
                self.projection.end(index, span.end);
                self.last = span.end;
                return;
            }
            self.projection.end(index, self.last);
        }
        if self.string.is_some() && span.start != self.last {
            self.end_string();
        }
        match kind {
            EventKind::String => {
                // Adjacent literals each start a fresh range. Only an escape or
                // interpolation immediately following the fragment can extend it.
                let continues = matches!(bytes.get(span.end as usize), Some(b'\\' | b'$'));
                if let Some(index) = self.string {
                    if !continues {
                        self.projection.end(index, span.end);
                        self.string = None;
                    }
                } else if continues {
                    self.string = Some(self.projection.string(span));
                } else {
                    self.projection
                        .leaf(kind, span, token, !self.expressions.is_empty());
                }
            }
            EventKind::Interpolation if token == TokenKind::InterpolationEnd => {
                self.end_string();
                self.projection.leaf(kind, span, token, true);
                self.end_expression(span.end);
            }
            EventKind::Interpolation if self.string.is_some() => {
                let expression = self.projection.interpolation(span);
                // Only braced substitutions can contain another string.
                if span.end == span.start + 1 {
                    self.shorthand = Some(expression);
                } else if let Some(string) = self.string.take() {
                    self.expressions.push((string, expression));
                }
            }
            EventKind::Escape => self.projection.leaf(kind, span, token, false),
            EventKind::Interpolation => {
                self.projection
                    .leaf(kind, span, token, !self.expressions.is_empty())
            }
            _ => {
                self.end_string();
                // An unterminated fragment can be followed by an ordinary token.
                self.token(token, span, Some(kind));
            }
        }
        self.last = span.end;
    }
}

impl<P: Projection> Sink for Syntax<'_, P> {
    fn reserve(&mut self, tokens: usize) {
        self.projection.reserve(tokens);
    }

    fn wants_markers(&self) -> bool {
        false
    }

    fn comment(&mut self, comment: Comment) {
        self.end_string();
        self.last = comment.span.end;
        self.projection.comment(comment);
    }

    #[inline]
    fn token(&mut self, token: TokenKind, span: Span, assigned: Option<EventKind>) {
        if !self.projection.buffered(self.string.is_some())
            && self.projection.simple(token, span, assigned)
        {
            self.last = span.end;
            return;
        }
        self.project(token, span, assigned);
    }

    fn event(&mut self, event: Event) {
        // The parser only splits a null-aware selector and joins operators.
        let token = match event.kind {
            EventKind::Delimiter => TokenKind::Dot,
            EventKind::Operator if self.source.as_bytes()[event.span.start as usize] == b'?' => {
                TokenKind::Question
            }
            _ => TokenKind::OtherOperator,
        };
        self.token(token, event.span, Some(event.kind));
    }
}
