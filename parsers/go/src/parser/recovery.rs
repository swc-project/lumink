//! A failed declaration can have already emitted several sections.
//! Discard them along with their operands before resuming parsing.

use super::*;

pub(super) struct Checkpoint {
    cursor: usize,
    depth: u32,
    sections: usize,
    reductions: usize,
    type_candidates: usize,
    candidates: usize,
    errors: usize,
}

impl<const REDUCTIONS: bool, S: Sink + ?Sized> Parser<'_, REDUCTIONS, S> {
    pub(super) fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            cursor: self.cursor,
            depth: self.depth,
            sections: self.output.sections.len(),
            reductions: self.output.reductions.len(),
            type_candidates: self.output.type_candidates.len(),
            candidates: self.candidates.len(),
            errors: self.errors.len(),
        }
    }

    pub(super) fn physical(&self, cursor: usize) -> usize {
        self.input[cursor..]
            .iter()
            .find(|item| item.id != TokenId::MAX)
            .map_or(self.output.tokens.len(), |item| item.id as usize)
    }

    #[cold]
    pub(super) fn note_error(&mut self) {
        let index = self.physical(self.cursor);
        if self.errors.last() != Some(&index) {
            self.errors.push(index);
        }
    }

    fn rollback(&mut self, start: Checkpoint, resume: usize) {
        debug_assert!(resume > start.cursor);
        if REDUCTIONS {
            self.output.sections.truncate(start.sections);
            self.output.reductions.truncate(start.reductions);
            self.output.type_candidates.truncate(start.type_candidates);
        }
        self.candidates.truncate(start.candidates);
        self.depth = start.depth;
        self.errors.truncate(start.errors);
        self.cursor = self.cursor.min(resume);
        self.note_error();
        let from = self.physical(start.cursor);
        let to = self.physical(resume);
        for token in &mut self.output.tokens[from..to] {
            token.role = None;
            token.structural_role = None;
            token.recovered = true;
        }
        self.cursor = resume;
    }

    // After an unfinished operator the scanner has emitted no semicolon.
    // A line break in a gap (including a block comment) is still useful.
    fn starts_line(&self, i: usize) -> bool {
        let prev = self.input[i - 1];
        if prev.kind == Semicolon {
            return true;
        }
        let start = self.output.tokens[prev.id as usize].span.end;
        let end = self.output.tokens[self.input[i].id as usize].span.start;
        self.source[start as usize..end as usize].contains('\n')
    }

    // A function literal is an expression. A function with a name, possibly
    // after a receiver, must start a new declaration even inside broken braces.
    pub(super) fn named_function(&self, i: usize) -> bool {
        let kind = |index: usize| self.input.get(index).map_or(Comment, |item| item.kind);
        if kind(i + 1) != ParenLeft {
            return kind(i + 1) == Ident;
        }
        let mut j = i + 2;
        while matches!(kind(j), Ident | Star | BracketLeft | BracketRight | Comma) {
            j += 1;
        }
        if kind(j) != ParenRight || kind(j + 1) != Ident {
            return false;
        }
        // A literal returning an instantiated type can also have the form
        // func(x T) Box[T]. Only a method has a parameter list after that.
        j += 2;
        if kind(j) == BracketLeft {
            let mut depth = 1;
            while depth > 0 {
                j += 1;
                match kind(j) {
                    BracketLeft => depth += 1,
                    BracketRight => depth -= 1,
                    Comment | Semicolon => return false,
                    _ => {}
                }
            }
            j += 1;
        }
        kind(j) == ParenLeft
    }

    #[cold]
    pub(super) fn recover_declaration(&mut self, start: Checkpoint) {
        let mut braces = 0usize;
        let mut resume = self.input.len();
        for i in start.cursor..self.input.len() {
            let item = self.input[i];
            match item.kind {
                BraceLeft => braces += 1,
                BraceRight => braces = braces.saturating_sub(1),
                Func | Import | Type | Var | Const if i > start.cursor && self.starts_line(i) => {
                    // A new function or an unindented declaration can also
                    // follow a missing closing brace in the previous one.
                    let offset = self.output.tokens[item.id as usize].span.start as usize;
                    if braces == 0 || item.kind == Func || self.source[..offset].ends_with('\n') {
                        resume = i;
                        break;
                    }
                }
                _ => {}
            }
        }
        self.rollback(start, resume);
    }

    #[cold]
    pub(super) fn recover_statement(&mut self, start: Checkpoint) -> Parsed {
        let mut braces = 0usize;
        let mut resume = self.input.len();
        for i in start.cursor..self.input.len() {
            let item = self.input[i];
            if item.kind == Func && self.named_function(i) {
                return Err(());
            }
            if braces == 0
                && i > start.cursor
                && (matches!(item.kind, Semicolon | BraceRight | Case | Default)
                    || self.starts_line(i))
            {
                resume = i;
                break;
            }
            match item.kind {
                BraceLeft => braces += 1,
                BraceRight => braces = braces.saturating_sub(1),
                _ => {}
            }
        }
        self.rollback(start, resume);
        Ok(())
    }
}
