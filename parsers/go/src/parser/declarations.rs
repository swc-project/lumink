use super::*;

impl<const REDUCTIONS: bool> Parser<'_, REDUCTIONS> {
    pub(super) fn file(&mut self, sink: &mut (impl Sink + ?Sized)) {
        if self.at(Package) {
            let start = self.checkpoint();
            if self.package().is_err() {
                self.recover_declaration(start);
            }
        } else {
            self.note_error();
        }
        self.flush(sink);
        while !self.at(Comment) {
            if self.eat(Semicolon) {
                continue;
            }
            let start = self.checkpoint();
            let result = match self.kind(0) {
                Func => self.function(),
                Import | Type | Var | Const => self.declaration(true),
                _ => Err(()),
            };
            if result.and_then(|()| self.separator()).is_err() {
                self.recover_declaration(start);
            }
            self.flush(sink);
        }
    }

    fn package(&mut self) -> Parsed {
        self.expect(Package)?;
        let name = self.expect(Ident)?;
        self.role(name, NameRole::Package);
        self.finish_section(Section::Package(name));
        self.separator()
    }

    pub(super) fn declaration(&mut self, package: bool) -> Parsed {
        let keyword = self.kind(0);
        self.bump()?;
        let grouped = self.eat(ParenLeft);
        let mut first = true;
        loop {
            if grouped && self.eat(ParenRight) {
                break;
            }
            match keyword {
                Import => {
                    let alias = if self.at(Ident) || self.at(Dot) {
                        let id = self.bump()?;
                        let role = if self.text(id) == "_" {
                            NameRole::BlankImport
                        } else {
                            NameRole::Import
                        };
                        self.role(id, role);
                        Some(id)
                    } else {
                        None
                    };
                    let path = self.expect(String)?;
                    self.role(path, NameRole::Import);
                    self.finish_section(Section::Import { alias, path });
                }
                Type => {
                    let id = self.expect(Ident)?;
                    self.emit(Reduction::BeginType(id));
                    if self.has_type_parameters() {
                        self.type_parameters()?;
                    }
                    let alias = self.eat(Assign);
                    self.role(
                        id,
                        if alias {
                            NameRole::Type
                        } else {
                            NameRole::TypeDefinition
                        },
                    );
                    self.typ()?;
                    self.emit(Reduction::EndType);
                    if package {
                        self.finish_section(Section::Type(id));
                    }
                }
                Var | Const => {
                    let constant = keyword == Const;
                    let role = if constant {
                        NameRole::Constant
                    } else {
                        NameRole::Assignment
                    };
                    let names = self.name_list(role)?;
                    let annotation = starts_type(self.kind(0));
                    if annotation {
                        self.typ()?;
                    }
                    let count = if self.eat(Assign) {
                        self.expression_list(false)?.0
                    } else if (!constant && annotation) || (constant && !first && !annotation) {
                        0
                    } else {
                        return Err(());
                    };
                    self.emit(Reduction::Values {
                        names,
                        count,
                        annotation,
                        constant,
                    });
                    if package {
                        self.finish_section(if constant {
                            Section::Const(names)
                        } else {
                            Section::Var(names)
                        });
                    }
                }
                _ => return Err(()),
            }
            if !grouped {
                break;
            }
            first = false;
            self.separator()?;
        }
        Ok(())
    }

    // A single [P *C] or [P (C)] can be an array length. A top-level
    // comma or an unambiguous type term forces a parameter list.
    fn has_type_parameters(&self) -> bool {
        if !self.at(BracketLeft) || self.kind(1) != Ident {
            return false;
        }
        match self.kind(2) {
            Comma | Tilde => true,
            BracketLeft => self.is_array_type(2),
            Star | ParenLeft => {
                let mut depth = i32::from(self.kind(2) == ParenLeft);
                let mut term_start = true;
                let mut structural = None;
                let mut previous = self.kind(2);
                for item in &self.input[self.cursor + 3..] {
                    if term_start {
                        match item.kind {
                            Tilde | BracketLeft | Struct | Interface | Map | Func | Chan => {
                                structural = Some(depth);
                                term_start = false;
                            }
                            ParenLeft | Arrow => {}
                            _ => term_start = false,
                        }
                    }
                    match item.kind {
                        Comma if depth == 0 => return true,
                        BracketRight if depth == 0 => return structural.is_some(),
                        // A literal or conversion in len([3]int{}) or
                        // len([]byte("x")) starts just like a constraint.
                        BraceLeft
                            if structural == Some(depth)
                                && !matches!(previous, Struct | Interface) =>
                        {
                            return false;
                        }
                        ParenLeft
                            if structural == Some(depth)
                                && matches!(previous, Ident | BracketRight | BraceRight) =>
                        {
                            return false;
                        }
                        BracketLeft | ParenLeft | BraceLeft => depth += 1,
                        BracketRight | ParenRight | BraceRight => depth -= 1,
                        Or if depth == 0 => term_start = true,
                        Star | Or => {}
                        op if depth == 0 && op.precedence() > 0 => return false,
                        _ => {}
                    }
                    previous = item.kind;
                }
                false
            }
            kind => starts_type(kind),
        }
    }

    fn type_parameters(&mut self) -> Parsed {
        self.expect(BracketLeft)?;
        if self.at(BracketRight) {
            self.note_error();
            self.bump()?;
            return Ok(());
        }
        // Constraints may refer to later parameters in the same list.
        // Defer just these reductions until every parameter has a binding.
        let mut constraints = Vec::new();
        loop {
            let first = self.expect(Ident)?;
            let mut last = first;
            loop {
                self.role(last, NameRole::TypeParameter);
                self.emit(Reduction::TypeParameter(last));
                if !self.eat(Comma) {
                    break;
                }
                last = self.expect(Ident)?;
            }
            if self.at(BracketRight) {
                self.note_error();
                break;
            }
            let start = self.output.reductions.len();
            self.constraint()?;
            self.emit(Reduction::Constraint(Names { first, last }));
            if REDUCTIONS {
                constraints.extend(self.output.reductions.drain(start..));
            }
            if !self.eat(Comma) || self.at(BracketRight) {
                break;
            }
        }
        self.expect(BracketRight)?;
        if REDUCTIONS {
            self.output.reductions.extend(constraints);
        }
        Ok(())
    }

    fn constraint(&mut self) -> Parsed {
        let mut union = None;
        loop {
            let tilde = if self.at(Tilde) {
                Some(self.bump()?)
            } else {
                None
            };
            self.typ()?;
            if let Some(id) = tilde {
                self.emit(Reduction::Unary(id));
            }
            if let Some(id) = union {
                self.emit(Reduction::Binary(id));
            }
            if !self.at(Or) {
                break;
            }
            union = Some(self.bump()?);
        }
        Ok(())
    }

    fn function(&mut self) -> Parsed {
        self.expect(Func)?;
        self.emit(Reduction::Signature);
        let method = self.at(ParenLeft);
        if method {
            self.fields(Field::Receiver)?;
        }
        let id = self.expect(Ident)?;
        self.role(
            id,
            if method {
                NameRole::Method
            } else {
                NameRole::Function
            },
        );
        let variadic = self.signature()?;
        self.emit(Reduction::EndSignature {
            name: Some(id),
            variadic,
            literal: false,
        });
        self.finish_section(Section::Signature { name: id, method });
        if self.at(BraceLeft) {
            self.block_contents()?;
            self.finish_section(Section::Body(id));
        }
        Ok(())
    }

    pub(super) fn function_type(&mut self, allow_literal: bool) -> Parsed<bool> {
        self.emit(Reduction::Signature);
        let variadic = self.signature()?;
        let literal = allow_literal && self.at(BraceLeft);
        self.emit(Reduction::EndSignature {
            name: None,
            variadic,
            literal,
        });
        if literal {
            self.block_contents()?;
            self.emit(Reduction::Leave);
        }
        Ok(literal)
    }

    fn signature(&mut self) -> Parsed<bool> {
        if self.at(BracketLeft) {
            self.type_parameters()?;
        }
        let variadic = self.fields(Field::Parameter)?;
        if self.at(ParenLeft) {
            self.fields(Field::Result)?;
        } else if starts_type(self.kind(0)) {
            self.typ()?;
            self.emit(Reduction::Field(Field::Result, None));
        }
        Ok(variadic)
    }

    fn fields(&mut self, field: Field) -> Parsed<bool> {
        self.expect(ParenLeft)?;
        let named = self.named_field();
        let mut variadic = false;
        while !self.at(ParenRight) {
            let names = if named {
                let role = if field == Field::Receiver {
                    NameRole::Receiver
                } else {
                    NameRole::Parameter
                };
                Some(self.name_list(role)?)
            } else {
                None
            };
            variadic = self.at(Ellipsis);
            if variadic {
                let op = self.bump()?;
                self.emit(Reduction::Operator(op));
            }
            self.type_inner(field == Field::Receiver)?;
            if variadic {
                self.emit(Reduction::Slice);
            }
            self.emit(Reduction::Field(field, names));
            if !self.eat(Comma) {
                break;
            }
        }
        self.expect(ParenRight)?;
        Ok(variadic)
    }

    // Parameter lists are either all named or all unnamed. After a possible
    // name list, [N]T introduces an array but [T] alone instantiates a type.
    fn named_field(&self) -> bool {
        if !self.at(Ident) {
            return false;
        }
        let after = self.after_names();
        match self.kind(after) {
            Ellipsis => true,
            BracketLeft => self.is_array_type(after),
            kind => starts_type(kind),
        }
    }

    fn is_array_type(&self, open: usize) -> bool {
        let mut depth = 1;
        let mut i = open + 1;
        while depth > 0 {
            match self.kind(i) {
                BracketLeft => depth += 1,
                BracketRight => depth -= 1,
                Comment => return false,
                _ => {}
            }
            i += 1;
        }
        starts_type(self.kind(i))
    }

    pub(super) fn typ(&mut self) -> Parsed {
        self.type_inner(false).map(|_| ())
    }

    fn type_inner(&mut self, receiver: bool) -> Parsed<Option<TokenId>> {
        self.descend()?;
        let mut embedded = None;
        match self.kind(0) {
            Ident => {
                let mut name = self.bump()?;
                if self.eat(Dot) {
                    let package = name;
                    self.role(package, NameRole::Qualifier);
                    name = self.expect(Ident)?;
                    self.emit(Reduction::QualifiedType { package, name });
                } else {
                    self.emit(Reduction::Name {
                        id: name,
                        type_position: true,
                    });
                }
                self.role(name, NameRole::Type);
                embedded = Some(name);
                if self.eat(BracketLeft) {
                    let mut count = 0;
                    loop {
                        if receiver && self.at(Ident) {
                            self.emit(Reduction::ReceiverParameter(self.input[self.cursor].id));
                        }
                        self.typ()?;
                        count += 1;
                        if !self.eat(Comma) || self.at(BracketRight) {
                            break;
                        }
                    }
                    self.expect(BracketRight)?;
                    self.emit(Reduction::Index {
                        count,
                        instance: true,
                    });
                }
            }
            Star => {
                let op = self.bump()?;
                self.emit(Reduction::Operator(op));
                embedded = self.type_inner(receiver)?;
                self.emit(Reduction::Pointer);
            }
            ParenLeft => {
                self.bump()?;
                self.type_inner(receiver)?;
                self.expect(ParenRight)?;
            }
            BracketLeft => {
                self.bump()?;
                let slice = self.eat(BracketRight);
                if !slice {
                    if self.at(Ellipsis) {
                        let op = self.bump()?;
                        self.emit(Reduction::Operator(op));
                    } else {
                        self.discard_expression(false)?;
                    }
                    if self.at(Comma) && self.kind(1) == BracketRight {
                        self.note_error();
                        self.bump()?;
                    }
                    self.expect(BracketRight)?;
                }
                self.typ()?;
                self.emit(if slice {
                    Reduction::Slice
                } else {
                    Reduction::Array
                });
            }
            Map => {
                self.bump()?;
                self.expect(BracketLeft)?;
                self.typ()?;
                self.expect(BracketRight)?;
                self.typ()?;
                self.emit(Reduction::Map);
            }
            Chan | Arrow => {
                if self.at(Arrow) {
                    let op = self.bump()?;
                    self.emit(Reduction::Operator(op));
                    self.expect(Chan)?;
                } else {
                    self.bump()?;
                    if self.at(Arrow) {
                        let op = self.bump()?;
                        self.emit(Reduction::Operator(op));
                    }
                }
                self.typ()?;
                self.emit(Reduction::Channel);
            }
            Func => {
                self.bump()?;
                self.function_type(false)?;
            }
            Struct | Interface => self.record()?,
            _ => return Err(()),
        }
        self.depth -= 1;
        Ok(embedded)
    }

    fn record(&mut self) -> Parsed {
        let interface = self.at(Interface);
        self.bump()?;
        self.expect(BraceLeft)?;
        self.emit(Reduction::Record { interface });
        while !self.eat(BraceRight) {
            if interface {
                if self.at(Ident) && self.kind(1) == ParenLeft {
                    let id = self.bump()?;
                    self.role(id, NameRole::InterfaceMethod);
                    self.function_type(false)?;
                    self.emit(Reduction::Field(Field::Method, Some(Names::one(id))));
                } else {
                    self.constraint()?;
                    self.emit(Reduction::Field(Field::Embedded, None));
                }
            } else {
                if self.named_field() {
                    let names = self.name_list(NameRole::Field)?;
                    self.typ()?;
                    self.emit(Reduction::Field(Field::Member, Some(names)));
                } else {
                    let name = self.type_inner(false)?;
                    self.emit(Reduction::Field(Field::Embedded, name.map(Names::one)));
                }
                self.eat(String);
            }
            self.separator()?;
        }
        self.emit(Reduction::EndRecord);
        Ok(())
    }
}

fn starts_type(kind: TokenKind) -> bool {
    matches!(
        kind,
        Ident | Struct | Interface | Func | Map | Chan | Star | Arrow | BracketLeft | ParenLeft
    )
}
