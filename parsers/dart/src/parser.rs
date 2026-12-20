use crate::{
    Binding, Event, EventKind as E, Group, Role, Sink, Span,
    lexer::{self, Kind, Token},
    span_text,
};

mod declarations;
mod expressions;
mod statements;
mod types;

const MAX_DEPTH: u8 = 96;

/// Parse a compilation unit with a custom event consumer.
///
/// # Panics
///
/// Panics before emitting any events if the input exceeds [`u32::MAX`] bytes.
pub fn parse_with(source: &str, sink: &mut (impl Sink + ?Sized)) {
    assert!(
        u32::try_from(source.len()).is_ok(),
        "Dart source exceeds 32-bit byte offsets"
    );
    let tokens = lexer::scan(source);
    sink.reserve(tokens.items.len() + tokens.comments.len());
    let mut parser = Parser {
        source,
        items: &tokens.items,
        overflow: &tokens.overflow,
        comments: &tokens.comments,
        next_comment: tokens.comments.first().map_or(u32::MAX, |c| c.span.start),
        recovery_indents: tokens.recovery_indents,
        pos: 0,
        depth: 0,
        sink,
    };
    parser.items(Context::Unit);
    parser.comments_before(source.len() as u32);
}

#[derive(Clone, Copy, PartialEq)]
enum Context<'a> {
    Unit,
    Member(&'a str),
    Local,
}

struct Parser<'a, 'sink, S: ?Sized> {
    source: &'a str,
    items: &'a [Token],
    overflow: &'a lexer::Overflow,
    comments: &'a [Event],
    next_comment: u32,
    recovery_indents: Vec<u32>,
    pos: usize,
    depth: u8,
    sink: &'sink mut S,
}

impl<'a, S: Sink + ?Sized> Parser<'a, '_, S> {
    fn at(&self, i: usize) -> Kind {
        self.items.get(i).map_or(Kind::Eof, |token| token.kind)
    }

    fn current(&self) -> Kind {
        self.at(self.pos)
    }

    fn next(&self) -> Kind {
        self.at(self.pos + 1)
    }

    fn current_span(&self) -> Span {
        self.items[self.pos].span(self.overflow)
    }

    fn spelling(&self) -> &'a str {
        self.items
            .get(self.pos)
            .map_or("", |t| span_text(self.source, t.span(self.overflow)))
    }

    fn word(&self, i: usize) -> bool {
        self.at(i).is_word()
    }

    fn close(&self, i: usize) -> Option<usize> {
        self.items.get(i)?.close(i, self.overflow)
    }

    // A comma separates fields only at the top level of a closed group.
    // Follow the scanner's links over nested lists and type arguments.
    fn has_field_separator(&self, mut i: usize, end: usize) -> bool {
        while i < end {
            if self.at(i) == Kind::Comma {
                return true;
            }
            i = self.close(i).unwrap_or(i) + 1;
        }
        false
    }

    fn interpolation_end(&self) -> bool {
        self.current() == Kind::InterpolationEnd
    }

    #[inline(never)]
    fn comments_before(&mut self, at: u32) {
        while let Some((comment, rest)) = self.comments.split_first() {
            if comment.span.start >= at {
                break;
            }
            self.sink.event(*comment);
            self.comments = rest;
        }
        self.next_comment = self.comments.first().map_or(u32::MAX, |c| c.span.start);
    }

    #[inline]
    fn emit(&mut self, kind: E, span: Span) {
        if span.is_empty() && !self.sink.wants_markers() {
            return;
        }
        if self.next_comment < span.start {
            self.comments_before(span.start);
        }
        self.sink.event(Event { kind, span });
    }

    #[inline]
    fn mark(&mut self, kind: E) {
        if !self.sink.wants_markers() {
            return;
        }
        let at = self
            .items
            .get(self.pos)
            .map_or(self.source.len() as u32, |t| t.start);
        self.emit(kind, (at..at).into());
    }

    // Common leaves need neither an extended span nor a trivia flush.
    #[inline]
    fn take(&mut self, kind: E) {
        if let Some(&token) = self.items.get(self.pos) {
            if token.len == 0 || self.next_comment < token.start {
                self.take_slow(kind, token);
            } else {
                self.sink.event(Event {
                    kind,
                    span: (token.start..token.start + u32::from(token.len)).into(),
                });
            }
            self.pos += 1;
        }
    }

    #[inline(never)]
    fn take_slow(&mut self, kind: E, token: Token) {
        self.emit(kind, token.span(self.overflow));
    }

    #[inline(always)]
    fn eat(&mut self, expected: Kind) -> bool {
        if self.current() != expected {
            return false;
        }
        self.bump_kind(expected);
        true
    }

    #[inline(always)]
    fn expect(&mut self, expected: Kind) {
        if !self.eat(expected) {
            self.mark(E::Error);
        }
    }

    fn end_brace(&mut self, open: usize) {
        if !self.recovery_indents.is_empty()
            && self.current() == Kind::RBrace
            && self.recovery_indents[open] > self.recovery_indents[self.pos]
        {
            // Recover the innermost mismatch once. Leave the physical '}'
            // for the enclosing scope, even if scanner links have shifted.
            self.recovery_indents.clear();
            self.mark(E::Error);
        } else {
            self.expect(Kind::RBrace);
        }
    }

    #[inline]
    fn name(&mut self, role: Role) {
        if self.word(self.pos) {
            self.take(E::Name(role));
        } else {
            self.mark(E::Error);
        }
    }

    fn declare(&mut self, binding: Binding) {
        self.name(Role::Declaration(binding));
    }

    fn bump(&mut self) {
        let Some(token) = self.items.get(self.pos) else {
            return;
        };
        self.bump_kind(token.kind);
    }

    // For a known delimiter or keyword the compiler can fold the event
    // classification into the caller.
    #[inline(always)]
    fn bump_kind(&mut self, token: Kind) {
        let kind = match token {
            Kind::True | Kind::False => E::Boolean,
            Kind::Null => E::Null,
            Kind::LParen
            | Kind::RParen
            | Kind::LBracket
            | Kind::RBracket
            | Kind::LBrace
            | Kind::RBrace => E::Bracket,
            Kind::Comma | Kind::Colon | Kind::Semicolon | Kind::Dot | Kind::At | Kind::Hash => {
                E::Delimiter
            }
            Kind::Gt => return self.shift(E::Operator),
            Kind::Number => E::Number,
            Kind::String => E::String,
            Kind::Escape => E::Escape,
            Kind::Dollar | Kind::InterpolationStart | Kind::InterpolationEnd => E::Interpolation,
            Kind::Error => E::Error,
            word if word.is_keyword() => E::Keyword,
            word if word.is_word() || word == Kind::InterpolatedName => E::Name(Role::Value),
            _ => E::Operator,
        };
        self.take(kind);
    }

    fn shift(&mut self, kind: E) {
        let mut span = self.current_span();
        self.pos += 1;
        while let Some(token) = self.items.get(self.pos) {
            if token.start != span.end {
                break;
            }
            let last = self.current() == Kind::Eq;
            if !last && (self.current() != Kind::Gt || span.end - span.start == 3) {
                break;
            }
            self.pos += 1;
            span.end = token.span(self.overflow).end;
            if last {
                break;
            }
        }
        self.emit(kind, span);
    }

    fn nested(&mut self, group: Group, body: impl FnOnce(&mut Self)) {
        if self.depth == MAX_DEPTH {
            self.mark(E::Error);
            let end = self.close(self.pos).map_or(self.pos + 1, |i| i + 1);
            while self.pos < end && self.pos < self.items.len() {
                self.bump();
            }
            return;
        }
        self.mark(E::Begin(group));
        self.depth += 1;
        body(self);
        self.depth -= 1;
        self.mark(E::End(group));
    }

    fn progress(&mut self, start: usize) {
        if self.pos == start {
            self.take(E::Error);
        }
    }
}
