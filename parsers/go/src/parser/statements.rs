use super::expressions::Form;
use super::*;

#[derive(Clone, Copy, PartialEq)]
enum Switch {
    Value,
    Type,
    Binding,
}

impl<const REDUCTIONS: bool> Parser<'_, REDUCTIONS> {
    fn block(&mut self) -> Parsed {
        self.emit(Reduction::Enter);
        self.block_contents()?;
        self.emit(Reduction::Leave);
        Ok(())
    }

    pub(super) fn block_contents(&mut self) -> Parsed {
        self.expect(BraceLeft)?;
        self.statements()?;
        if self.at(Comment) {
            // Close the scope at EOF so earlier statements remain usable.
            self.note_error();
        } else {
            self.expect(BraceRight)?;
        }
        Ok(())
    }

    fn statements(&mut self) -> Parsed {
        while !matches!(self.kind(0), Comment | BraceRight | Case | Default) {
            if self.at(Func) && self.named_function(self.cursor) {
                // A named function starts a new top-level declaration.
                return Err(());
            }
            if self.eat(Semicolon) {
                continue;
            }
            if self.at(Ident) && self.kind(1) == Colon {
                self.label(true)?;
                self.bump()?;
                continue;
            }
            let start = self.checkpoint();
            if self.statement().and_then(|()| self.separator()).is_err() {
                self.recover_statement(start)?;
            }
        }
        Ok(())
    }

    fn label(&mut self, definition: bool) -> Parsed {
        let name = self.expect(Ident)?;
        self.role(name, NameRole::Label);
        self.emit(Reduction::Label {
            id: name,
            definition,
        });
        Ok(())
    }

    fn statement(&mut self) -> Parsed {
        self.descend()?;
        match self.kind(0) {
            Var | Const | Type => self.declaration(false)?,
            If | For | Switch => {
                let keyword = self.kind(0);
                self.bump()?;
                self.emit(Reduction::Enter);
                let mut tag = Switch::Value;
                if !self.at(BraceLeft) {
                    if !self.at(Semicolon) {
                        tag = self.simple(true, keyword == Switch)?;
                    }
                    if self.eat(Semicolon) {
                        if tag != Switch::Value {
                            return Err(());
                        }
                        if !self.at(BraceLeft) && !self.at(Semicolon) {
                            tag = self.simple(true, keyword == Switch)?;
                        }
                        if keyword == For {
                            self.expect(Semicolon)?;
                            if !self.at(BraceLeft) {
                                self.simple(true, false)?;
                            }
                        }
                    }
                }
                // Preserve the completed header when stray delimiters precede the block.
                if matches!(self.kind(0), ParenRight | BracketRight) {
                    self.note_error();
                    while matches!(self.kind(0), ParenRight | BracketRight) {
                        let id = self.bump()?;
                        self.output.tokens[id as usize].recovered = true;
                    }
                }
                if keyword == Switch {
                    self.clauses(false, tag)?;
                } else {
                    self.block()?;
                    if keyword == If && self.eat(Else) {
                        if self.at(If) {
                            self.statement()?;
                        } else {
                            self.block()?;
                        }
                    }
                }
                self.emit(Reduction::Leave);
            }
            Select => {
                self.bump()?;
                self.clauses(true, Switch::Value)?;
            }
            Return => {
                self.bump()?;
                if !matches!(self.kind(0), Semicolon | BraceRight) {
                    let (count, _) = self.expression_list(false)?;
                    for _ in 0..count {
                        self.emit(Reduction::Discard);
                    }
                }
            }
            Go | Defer => {
                self.bump()?;
                self.discard_expression(false)?;
            }
            Break | Continue | Goto | Fallthrough => {
                self.bump()?;
                if self.at(Ident) {
                    self.label(false)?;
                }
            }
            BraceLeft => self.block()?,
            _ => {
                self.simple(false, false)?;
            }
        }
        self.depth -= 1;
        Ok(())
    }

    fn simple(&mut self, header: bool, switch: bool) -> Parsed<Switch> {
        // Delay binding a short declaration until all its RHS uses have
        // resolved, including those in nested function literals.
        if self.at(Ident) && self.kind(self.after_names()) == Define {
            let names = self.name_list(NameRole::Assignment)?;
            let op = self.expect(Define)?;
            if self.eat(Range) {
                let (count, _) = self.expression_list(header)?;
                if count != 1 {
                    return Err(());
                }
                self.emit(Reduction::Range(names));
                return Ok(Switch::Value);
            }
            self.emit(Reduction::Operator(op));
            let (count, form) = self.expression_list(header)?;
            if switch && count == 1 && form == Form::Guard {
                self.emit(Reduction::Guard(names.first));
                return Ok(Switch::Binding);
            }
            self.emit(Reduction::Define { names, count });
            return Ok(Switch::Value);
        }
        if self.eat(Range) {
            self.discard_expression(header)?;
            return Ok(Switch::Value);
        }
        let form = self.left_list(header)?;
        if switch && form == Form::Guard {
            return Ok(Switch::Type);
        }
        match self.kind(0) {
            Inc | Dec => {
                let op = self.bump()?;
                self.emit(Reduction::Operator(op));
            }
            Assign | AddAssign | SubAssign | MulAssign | QuoAssign | RemAssign | AndAssign
            | OrAssign | XorAssign | ShlAssign | ShrAssign | AndNotAssign | Arrow => {
                let op = self.bump()?;
                if !self.eat(Range) {
                    self.emit(Reduction::Operator(op));
                }
                let (count, _) = self.expression_list(header)?;
                for _ in 0..count {
                    self.emit(Reduction::Discard);
                }
            }
            _ => {}
        }
        Ok(Switch::Value)
    }

    fn clauses(&mut self, select: bool, tag: Switch) -> Parsed {
        self.expect(BraceLeft)?;
        while !self.eat(BraceRight) {
            let default = self.eat(Default);
            if !default {
                self.expect(Case)?;
            }
            if select {
                self.emit(Reduction::Enter);
                if !default {
                    self.simple(false, false)?;
                }
            } else {
                let mut count = 0;
                if !default {
                    if tag == Switch::Value {
                        (count, _) = self.expression_list(false)?;
                    } else {
                        loop {
                            self.typ()?;
                            count += 1;
                            if !self.eat(Comma) {
                                break;
                            }
                        }
                    }
                }
                if tag == Switch::Binding {
                    self.emit(Reduction::Case(count));
                } else {
                    for _ in 0..count {
                        self.emit(Reduction::Discard);
                    }
                    self.emit(Reduction::Enter);
                }
            }
            self.expect(Colon)?;
            self.statements()?;
            self.emit(Reduction::Leave);
        }
        if tag == Switch::Binding {
            self.emit(Reduction::EndGuard);
        }
        Ok(())
    }
}
