use std::range::Range;

use super::*;
use crate::reduction::TypeName;

const UNARY_PRECEDENCE: u8 = 6;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Form {
    Ident,
    Selector,
    Index,
    Instantiation,
    Paren,
    CompositeType,
    Structural,
    Guard,
    Other,
}

/// Only the current operand may still change its role. Keep its head and
/// candidate names until a suffix disambiguates it, never its children.
#[derive(Clone, Copy)]
struct Operand {
    form: Form,
    head: Option<TokenId>,
    qualifier: Option<TokenId>,
    arguments: Option<Range<usize>>,
    type_candidate: bool,
}

impl Operand {
    fn new(form: Form) -> Self {
        Self {
            form,
            head: None,
            qualifier: None,
            arguments: None,
            type_candidate: matches!(form, Form::CompositeType | Form::Structural | Form::Ident),
        }
    }
}

impl<const REDUCTIONS: bool> Parser<'_, REDUCTIONS> {
    pub(super) fn expression_list(&mut self, header: bool) -> Parsed<(u32, Form)> {
        let first = self.expression(header, 1)?;
        let mut count = 1;
        while self.eat(Comma) {
            self.expression(header, 1)?;
            count += 1;
        }
        Ok((count, first.form))
    }

    pub(super) fn discard_expression(&mut self, header: bool) -> Parsed {
        self.expression(header, 1)?;
        self.emit(Reduction::Discard);
        Ok(())
    }

    pub(super) fn left_list(&mut self, header: bool) -> Parsed<Form> {
        let start = self.cursor;
        let (count, form) = self.expression_list(header)?;
        for _ in 0..count {
            self.emit(Reduction::Discard);
        }
        if self.at(Define) || self.at(Assign) {
            // A subscript reads its container. Only directly spelled names
            // and selectors take the assignment scope.
            let mut depth = 0;
            let mut target = true;
            for item in self.input[start..self.cursor].iter().rev() {
                match item.kind {
                    BracketRight | ParenRight | BraceRight => {
                        depth += 1;
                        target = false;
                    }
                    BracketLeft | ParenLeft | BraceLeft => depth -= 1,
                    Comma if depth == 0 => target = true,
                    Ident if target => self.mark(item.id, NameRole::Assignment, Target::Direct),
                    _ => {}
                }
            }
        }
        Ok(form)
    }

    fn expression(&mut self, header: bool, min: u8) -> Parsed<Operand> {
        self.descend()?;
        let mut value = self.operand(header)?;
        loop {
            value = match self.kind(0) {
                Dot => self.selector(value)?,
                BracketLeft => self.index(value)?,
                ParenLeft => {
                    self.call(value)?;
                    Operand::new(Form::Other)
                }
                BraceLeft
                    if value.form == Form::CompositeType
                        || (!header
                            && matches!(
                                value.form,
                                Form::Ident | Form::Selector | Form::Index | Form::Instantiation
                            )) =>
                {
                    self.as_type(value, Target::Both);
                    self.emit(Reduction::Composite(value.head.map(|name| TypeName {
                        qualifier: value.qualifier,
                        name,
                    })));
                    self.literal_value()?;
                    Operand::new(Form::Other)
                }
                kind => {
                    let prec = kind.precedence();
                    if prec < min {
                        break;
                    }
                    let id = self.bump()?;
                    self.expression(header, prec + 1)?;
                    self.emit(Reduction::Binary(id));
                    Operand::new(Form::Other)
                }
            };
        }
        self.depth -= 1;
        Ok(value)
    }

    fn operand(&mut self, header: bool) -> Parsed<Operand> {
        if let op @ (Add | Sub | Not | Xor | Star | And | Arrow | Tilde) = self.kind(0)
            && !(op == Arrow && self.kind(1) == Chan)
        {
            let id = self.bump()?;
            // The operand includes selectors, indices and calls, but no binary operator.
            let mut inner = self.expression(header, UNARY_PRECEDENCE)?;
            self.emit(Reduction::Unary(id));
            if op == Star {
                if let Some(root) = inner.head {
                    self.as_type(
                        inner,
                        Target::IfType {
                            root,
                            builtin: None,
                        },
                    );
                }
                inner.form = Form::Other;
                return Ok(inner);
            }
            return Ok(Operand::new(Form::Other));
        }
        Ok(match self.kind(0) {
            Ident => {
                let id = self.bump()?;
                self.emit(Reduction::Name {
                    id,
                    type_position: false,
                });
                Operand {
                    head: Some(id),
                    ..Operand::new(Form::Ident)
                }
            }
            Integer | Float | Imag | String | Rune => {
                let id = self.bump()?;
                self.emit(Reduction::Literal(id));
                Operand::new(Form::Other)
            }
            ParenLeft => {
                self.bump()?;
                let mut inner = self.expression(false, 1)?;
                self.expect(ParenRight)?;
                self.emit(Reduction::Paren);
                inner.form = Form::Paren;
                inner
            }
            Func => {
                self.bump()?;
                let literal = self.function_type(true)?;
                Operand::new(if literal {
                    Form::Other
                } else {
                    Form::Structural
                })
            }
            Map | Struct | BracketLeft => {
                self.typ()?;
                Operand::new(Form::CompositeType)
            }
            // A literal may inherit its type from an assignment, return
            // value or call argument. The surrounding block is consumed
            // separately by the statement parser.
            BraceLeft => {
                self.emit(Reduction::ImplicitComposite);
                self.literal_value()?;
                Operand::new(Form::Other)
            }
            Chan | Interface | Arrow => {
                self.typ()?;
                Operand::new(Form::Structural)
            }
            _ => return Err(()),
        })
    }

    fn selector(&mut self, base: Operand) -> Parsed<Operand> {
        self.bump()?;
        if self.eat(ParenLeft) {
            let guard = self.eat(Type);
            if !guard {
                self.typ()?;
                self.emit(Reduction::Assert);
            }
            self.expect(ParenRight)?;
            return Ok(Operand::new(if guard { Form::Guard } else { Form::Other }));
        }
        let id = self.expect(Ident)?;
        self.role(id, NameRole::Property);
        self.emit(Reduction::Selector(id));
        Ok(Operand {
            form: Form::Selector,
            head: Some(id),
            qualifier: if base.form == Form::Ident {
                base.head
            } else {
                None
            },
            type_candidate: base.form == Form::Ident,
            arguments: None,
        })
    }

    // Only a named type or qualifier can still need a role. Structural
    // types have already classified their own fields and array lengths.
    fn index_argument(&mut self) -> Parsed<Option<Form>> {
        let start = self.candidates.len();
        let arg = self.expression(false, 1)?;
        if !arg.type_candidate || arg.arguments.is_none() {
            self.candidates.truncate(start);
        }
        if arg.type_candidate {
            if let Some(id) = arg.qualifier {
                self.candidates.push((id, NameRole::Qualifier));
            }
            if let Some(id) = arg.head {
                self.candidates.push((id, NameRole::Type));
            }
        }
        Ok(arg.type_candidate.then_some(arg.form))
    }

    fn index(&mut self, mut base: Operand) -> Parsed<Operand> {
        self.bump()?;
        if self.at(BracketRight) {
            // Empty brackets still delimit the index. Keep its base and
            // recover before parsing the rest of the expression.
            self.note_error();
            self.bump()?;
            self.emit(Reduction::Index {
                count: 0,
                instance: false,
            });
            return Ok(Operand::new(Form::Other));
        }
        let start = self.candidates.len();
        let has_first = !self.at(Colon);
        let first = if has_first {
            self.index_argument()?
        } else {
            None
        };
        if self.eat(Colon) {
            self.candidates.truncate(start);
            if has_first {
                self.emit(Reduction::Discard);
            }
            if !self.at(BracketRight) {
                self.discard_expression(false)?;
                if self.eat(Colon) {
                    self.discard_expression(false)?;
                }
            }
            self.expect(BracketRight)?;
            self.emit(Reduction::Reslice);
            return Ok(Operand::new(Form::Other));
        }
        let mut count = 1;
        let mut candidate = first.is_some();
        // A structural type or a comma rules out indexing. A lone name
        // in f[i]() may still be an ordinary subscript.
        let mut instance = matches!(
            first,
            Some(Form::Structural | Form::CompositeType | Form::Instantiation)
        );
        while self.eat(Comma) {
            instance = true;
            if self.at(BracketRight) {
                break;
            }
            candidate &= self.index_argument()?.is_some();
            count += 1;
        }
        self.expect(BracketRight)?;
        self.emit(Reduction::Index { count, instance });
        base.type_candidate &= candidate && matches!(base.form, Form::Ident | Form::Selector);
        base.form = if instance {
            Form::Instantiation
        } else {
            Form::Index
        };
        base.arguments = Some((start..self.candidates.len()).into());
        if count > 1 {
            self.as_type(base, Target::Structural);
            self.argument_types(base, Target::Direct);
        }
        Ok(base)
    }

    fn call(&mut self, callee: Operand) -> Parsed {
        self.bump()?;
        let mut count = 0;
        let mut dots = false;
        while !self.at(ParenRight) {
            let argument = self.expression(false, 1)?;
            if count == 0
                && callee.form == Form::Ident
                && let Some(id) = callee.head
                && matches!(self.text(id), "new" | "make")
            {
                self.as_type(argument, Target::Direct);
                if let Some(root) = argument.head {
                    self.as_type(
                        argument,
                        Target::IfType {
                            root,
                            builtin: Some(id),
                        },
                    );
                }
            }
            count += 1;
            if self.at(Ellipsis) {
                dots = true;
                let id = self.bump()?;
                self.emit(Reduction::Operator(id));
            }
            if !self.eat(Comma) {
                break;
            }
            if dots {
                break;
            }
        }
        self.expect(ParenRight)?;
        self.emit(Reduction::Call(count));
        let Some(head) = callee.head else {
            return Ok(());
        };
        let method = callee.form == Form::Selector || callee.qualifier.is_some();
        let role = if method {
            NameRole::MethodCall
        } else {
            NameRole::Call
        };
        if callee.form == Form::Paren {
            self.as_type(callee, Target::Direct);
        } else {
            self.mark(head, role, Target::Direct);
            self.argument_types(callee, Target::Direct);
        }
        // A single argument can be a conversion to an instantiated type.
        // With multiple arguments an indexed value may be the callee.
        if callee.arguments.is_some() && callee.type_candidate && count == 1 && !dots {
            self.as_type(callee, Target::Structural);
        } else if matches!(
            callee.form,
            Form::Ident | Form::Selector | Form::Instantiation
        ) {
            self.mark(head, role, Target::Structural);
        }
        Ok(())
    }

    fn as_type(&mut self, operand: Operand, target: Target) {
        if let Some(id) = operand.qualifier {
            self.mark(id, NameRole::Qualifier, target);
        }
        if let Some(id) = operand.head {
            self.mark(id, NameRole::Type, target);
        }
        self.argument_types(operand, target);
    }

    fn argument_types(&mut self, operand: Operand, target: Target) {
        if let Some(names) = operand.arguments {
            for index in names {
                let (id, role) = self.candidates[index];
                self.mark(id, role, target);
            }
        }
    }

    fn literal_value(&mut self) -> Parsed {
        self.descend()?;
        self.expect(BraceLeft)?;
        while !self.at(BraceRight) {
            if self.at(Ident) && self.kind(1) == Colon {
                let key = self.bump()?;
                self.role(key, NameRole::Key);
                self.emit(Reduction::Key(key));
                self.bump()?;
                self.element()?;
            } else {
                self.element()?;
                if self.eat(Colon) {
                    self.element()?;
                }
            }
            if !self.eat(Comma) {
                break;
            }
        }
        // A missing trailing comma leaves a semicolon before the closing
        // brace. All elements have already been parsed.
        if self.at(Semicolon) && self.kind(1) == BraceRight {
            self.note_error();
            self.bump()?;
        }
        self.expect(BraceRight)?;
        self.depth -= 1;
        Ok(())
    }

    fn element(&mut self) -> Parsed {
        if self.at(BraceLeft) {
            self.emit(Reduction::Nested);
            self.literal_value()?;
            self.emit(Reduction::Discard);
        } else {
            self.discard_expression(false)?;
        }
        Ok(())
    }
}
