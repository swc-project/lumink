use crate::{
    Error, Event, EventKind as E, LuaVersion, Output, ParseOptions, Region, Role, SourceTooLarge,
    Span, TokenKind as T,
    lexer::{Lexer, Token},
    reduction::{Field, Function, Reduction, ReductionKind as R},
    span_text,
};

mod expr;
mod recovery;
mod statement;

pub(super) fn run(
    source: &str,
    options: ParseOptions,
    flush: impl FnMut(&mut Output),
) -> Result<Output, SourceTooLarge> {
    check_len(source.len())?;
    let mut lexer = Lexer::new(source, options.version);
    let current = lexer.next();
    Ok(if options.reductions {
        Parser::<true>::new(lexer, current).file(flush)
    } else {
        Parser::<false>::new(lexer, current).file(flush)
    })
}

fn check_len(len: usize) -> Result<(), SourceTooLarge> {
    u32::try_from(len).map(|_| ()).map_err(|_| SourceTooLarge)
}

struct Parser<'a, const REDUCTIONS: bool> {
    lexer: Lexer<'a>,
    current: Token,
    // Contextual words, named fields and safe calls need one lookahead.
    // Intervening comments are delivered immediately after that token's owner.
    next: Option<Token>,
    trivia: Vec<Token>,
    output: Output,
    end: u32,
    depth: u32,
    errors: usize,
    unwinding: bool,
}

impl<'a, const REDUCTIONS: bool> Parser<'a, REDUCTIONS> {
    fn new(lexer: Lexer<'a>, current: Token) -> Self {
        let capacity = (lexer.source.len() / 4 + 16).min(1024);
        Self {
            lexer,
            current,
            next: None,
            trivia: Vec::new(),
            output: Output {
                events: Vec::with_capacity(capacity),
                reductions: Vec::with_capacity(if REDUCTIONS { capacity / 2 } else { 0 }),
            },
            end: 0,
            depth: 0,
            errors: 0,
            unwinding: false,
        }
    }

    // Only delivery knows the consumer. All projections share the grammar,
    // scanner, lookahead and recovery for each of the two reduction modes.
    fn file(mut self, mut flush: impl FnMut(&mut Output)) -> Output {
        self.comments();
        // Finish batches only at a statement boundary. A trailing comment
        // travels with its owner even when a large statement spans the batch.
        while !self.at(T::Eof) {
            self.unwinding = false;
            self.statement();
            if self.output.events.len() >= 256 && !self.at(T::Eof) {
                flush(&mut self.output);
            }
        }
        if !self.output.events.is_empty() {
            flush(&mut self.output);
        }
        self.output
    }

    fn at(&self, kind: T) -> bool {
        self.current.kind == kind
    }

    fn peek(&mut self) -> T {
        if let Some(next) = self.next {
            return next.kind;
        }
        let token = self.significant();
        self.next = Some(token);
        token.kind
    }

    #[inline]
    fn significant(&mut self) -> Token {
        let token = self.lexer.next();
        if comment(token.kind) {
            self.after_comments(token)
        } else {
            token
        }
    }

    #[inline(never)]
    fn after_comments(&mut self, mut token: Token) -> Token {
        while comment(token.kind) {
            self.trivia.push(token);
            token = self.lexer.next();
        }
        token
    }

    fn emit(&mut self, kind: E, span: Span) {
        if matches!(kind, E::Error(_)) {
            self.errors += 1;
        }
        self.output.events.push(Event {
            kind,
            span,
            recovered: false,
        });
    }

    fn here(&mut self, kind: E) {
        let start = self.current.span.start;
        self.emit(kind, (start..start).into());
    }

    fn complete(&mut self, kind: E, start: u32) {
        self.emit(kind, (start..self.end.max(start)).into());
    }

    fn reduce(&mut self, kind: R, span: Span) {
        if REDUCTIONS {
            self.output
                .reductions
                .push((self.output.events.len(), Reduction { kind, span }));
        }
    }

    fn reduce_here(&mut self, kind: R) {
        let start = self.current.span.start;
        self.reduce(kind, (start..start).into());
    }

    fn finish(&mut self, kind: R, start: u32) {
        self.reduce(kind, (start..self.end.max(start)).into());
    }

    fn emit_token(&mut self, token: Token, role: Role) {
        self.emit(E::Token(token.kind, role), token.span);
        if token.unfinished {
            self.unfinished_literal(token);
        }
    }

    #[inline(never)]
    fn comments(&mut self) {
        while comment(self.current.kind) {
            self.emit_token(self.current, Role::Plain);
            self.current = self.lexer.next();
        }
    }

    fn emit_current(&mut self, role: Role) -> Span {
        let token = self.current;
        debug_assert_ne!(token.kind, T::Eof);
        self.emit_token(token, role);
        self.end = token.span.end;
        token.span
    }

    fn consume_lookahead(&mut self, next: Token) {
        if !self.trivia.is_empty() {
            self.advance_lookahead();
        }
        self.current = next;
    }

    #[inline(always)]
    fn bump_as(&mut self, role: Role) -> Span {
        let span = self.emit_current(role);
        if let Some(next) = self.next {
            self.next = None;
            self.consume_lookahead(next);
        } else {
            self.current = self.lexer.next();
            if comment(self.current.kind) {
                self.comments();
            }
        }
        span
    }

    #[inline(never)]
    fn advance_lookahead(&mut self) {
        for i in 0..self.trivia.len() {
            self.emit_token(self.trivia[i], Role::Plain);
        }
        self.trivia.clear();
    }

    #[inline(always)]
    fn bump(&mut self) -> Span {
        self.bump_as(Role::Plain)
    }

    fn eat(&mut self, kind: T) -> bool {
        if !self.at(kind) {
            return false;
        }
        self.bump();
        true
    }

    fn expect_as(&mut self, kind: T, role: Role) -> bool {
        if self.at(kind) {
            self.bump_as(role);
            true
        } else {
            self.here(E::Error(Error::Missing(kind)));
            false
        }
    }

    fn expect(&mut self, kind: T) {
        self.expect_as(kind, Role::Plain);
    }

    fn unexpected(&mut self) {
        self.emit(E::Error(Error::Unexpected), self.current.span);
        self.bump();
    }

    // All recursive cycles cross either a block or a subexpression. Don't
    // recurse into untrusted text after the limit, even during recovery.
    #[inline]
    fn enter(&mut self) -> bool {
        if self.unwinding {
            return false;
        }
        if self.depth < 80 {
            self.depth += 1;
            return true;
        }
        self.nesting_limit();
        false
    }
}

fn comment(kind: T) -> bool {
    matches!(kind, T::Comment | T::LongComment)
}

#[test]
#[cfg(target_pointer_width = "64")]
fn checks_before_narrowing() {
    assert!(check_len(u32::MAX as usize).is_ok());
    assert_eq!(check_len(u32::MAX as usize + 1), Err(SourceTooLarge));
}
