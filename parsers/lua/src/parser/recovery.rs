//! Checkpoints only affect the current production. Scanning never rewinds.
//! Keep physical tokens and regions for syntax while dropping incomplete
//! operands, writes and declarations together.

use super::*;

pub(super) struct Checkpoint {
    events: usize,
    reductions: usize,
    errors: usize,
}

impl<const REDUCTIONS: bool> Parser<'_, REDUCTIONS> {
    #[cold]
    pub(super) fn unfinished_literal(&mut self, token: Token) {
        let errors = self.errors;
        self.emit(E::Error(Error::UnfinishedLiteral), token.span);
        // An unfinished trailing comment cannot invalidate its owner.
        if comment(token.kind) {
            self.errors = errors;
        }
    }

    #[cold]
    pub(super) fn nesting_limit(&mut self) {
        self.here(E::Error(Error::NestingLimit));
        self.unwinding = true;
        while !matches!(
            self.current.kind,
            T::Local | T::Function | T::For | T::While | T::If | T::Return | T::Repeat | T::Eof
        ) {
            if self.at(T::Name)
                && self.lexer.source[self.end as usize..self.current.span.start as usize]
                    .contains(['\r', '\n'])
            {
                break;
            }
            self.bump();
        }
    }

    pub(super) fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            events: self.output.events.len(),
            reductions: self.output.reductions.len(),
            errors: self.errors,
        }
    }

    pub(super) fn recover(&mut self, start: Checkpoint) -> bool {
        if self.errors == start.errors {
            return false;
        }
        self.rollback(start);
        true
    }

    #[cold]
    fn rollback(&mut self, start: Checkpoint) {
        if REDUCTIONS {
            self.output.reductions.truncate(start.reductions);
        }
        for event in &mut self.output.events[start.events..] {
            if matches!(event.kind, E::Token(T::Name, _)) {
                event.recovered = true;
            }
        }
    }
}
