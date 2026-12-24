use super::*;

impl Parser<'_, '_> {
    pub(super) fn tag(&mut self) {
        if self.rest.starts_with("@[") {
            self.token(E::Tag, 2);
            self.attributes();
            return self.description();
        }
        if self.rest.starts_with("@<") {
            self.token(E::Tag, 2);
            self.list(To::Discard);
            self.eat(b'>');
            return self.description();
        }
        let (tag, _) = cursor::identifier(&self.rest[1..]);
        self.token(E::Tag, tag.len() + 1);
        match tag {
            "class" | "interface" => {
                self.flags();
                self.name(N::Class);
                self.generics(true);
                if self.eat(b':') {
                    self.list(To::Base);
                }
            }
            "enum" => {
                self.flags();
                self.name(N::Enum);
                if self.eat(b':') {
                    self.apply(To::Discard);
                }
                while self.has_alternative() {
                    self.line();
                    self.marker();
                    match self.byte() {
                        b'\'' | b'"' => {
                            self.quoted(E::LiteralString);
                        }
                        b'0'..=b'9' => {
                            let len = self.rest.bytes().take_while(u8::is_ascii_digit).count();
                            self.token(E::Number, len);
                        }
                        _ => {
                            self.name(N::Other);
                        }
                    }
                    self.rest = "";
                }
                return;
            }
            "alias" => {
                self.flags();
                let name = self.name(N::Alias);
                self.generics(true);
                let target = name.map_or(To::Discard, To::Alias);
                if self.at(b'#') {
                    self.describe();
                }
                let start = self.pos();
                let base = !self.rest.is_empty();
                if base {
                    self.ty(false);
                    self.describe();
                }
                self.variants(start, u32::from(base));
                self.reduce(Type::Apply(target), start);
            }
            "field" => {
                let name = self.field_key();
                self.optional(N::Field);
                self.apply(To::Field(name));
            }
            "param" => {
                let target = if self.rest.starts_with("...") {
                    self.token(E::Name(N::Parameter), 3);
                    To::Vararg
                } else {
                    self.name(N::Parameter).map_or(To::Discard, To::Parameter)
                };
                self.optional(N::Parameter);
                self.apply(target);
            }
            "vararg" => self.apply(To::Vararg),
            "return" => loop {
                self.apply(To::Return);
                if self.rest.starts_with("...") {
                    self.token(E::Name(N::Return), 3);
                } else {
                    self.name(N::Return);
                }
                if !self.eat(b',') {
                    break;
                }
            },
            "type" => self.list(To::Local),
            "generic" => self.generics(false),
            "as" | "overload" => {
                self.apply(if tag == "as" { To::As } else { To::Overload });
                if self.eat(b',') {
                    self.list(To::Discard);
                }
            }
            "return_overload" => self.list(To::Discard),
            "module" if matches!(self.byte(), b'"' | b'\'') => {
                self.quoted(E::Module);
            }
            "using" | "source" if matches!(self.byte(), b'"' | b'\'') => {
                self.quoted(E::LiteralString);
            }
            "attribute" => {
                self.name(N::Attribute);
                self.parameters(N::Other);
            }
            "operator" => {
                let grouped = self.eat(b'(');
                let call = self.word() == "call";
                self.name(N::Operator);
                if grouped {
                    self.eat(b')');
                } else if self.eat(b'(') {
                    self.list(To::Discard);
                    self.eat(b')');
                }
                if self.eat(b':') {
                    self.apply(if call { To::Call } else { To::Discard });
                }
            }
            "diagnostic" => {
                self.name(N::Diagnostic);
                if self.eat(b':') {
                    while self.name(N::DiagnosticCode).is_some() && self.eat(b',') {}
                }
            }
            "meta" => {
                self.name(N::Meta);
            }
            "namespace" | "using" => {
                self.name(N::Namespace);
            }
            "language" | "mapping" => {
                self.name(N::Other);
            }
            "version" => self.versions(),
            "see" => {
                let word = self.word();
                if word.is_empty() {
                    return;
                }
                self.token(E::See, word.len());
            }
            "source" | "schema" => return,
            "cast" | "return_cast" => self.cast(tag == "cast"),
            _ => {
                if !self.long && !self.rest.is_empty() {
                    self.token(E::Documentation, self.rest.len());
                }
                return;
            }
        }
        self.description();
    }

    fn field_key(&mut self) -> Key {
        let word = self.word();
        match word {
            "public" | "private" | "protected" | "package" => {
                self.token(E::Modifier, word.len());
            }
            "readonly" => {
                self.take(word.len());
            }
            "" => {}
            _ => return Key::Name(self.token(E::Name(N::Field), word.len())),
        }
        self.key(N::Field)
    }

    fn optional(&mut self, role: N) {
        if self.at(b'?') {
            self.token(E::Optional(role), 1);
        }
    }

    fn description(&mut self) {
        if self.rest.is_empty() && self.tail.is_empty() && self.last < self.end && !self.long {
            self.emit(E::TrailingSpace, (self.last..self.end).into());
        } else {
            self.describe();
        }
    }

    pub(super) fn has_alternative(&self) -> bool {
        self.continuation().is_some_and(|s| s.starts_with('|'))
    }

    pub(super) fn variants(&mut self, start: u32, mut count: u32) {
        loop {
            // A description may precede the first variant or any later one.
            while self
                .continuation()
                .is_some_and(|s| !s.starts_with(['@', '|']))
            {
                self.line();
                self.rest = "";
            }
            if !self.has_alternative() {
                break;
            }
            self.line();
            self.marker();
            self.ty(false);
            count += 1;
            if !self.rest.is_empty() {
                self.token(E::VariantDescription, self.rest.len());
            }
        }
        match count {
            0 => self.reduce(Type::Unknown, start),
            1 => {}
            n => self.reduce(Type::Union(n), start),
        }
    }

    fn marker(&mut self) {
        let len = if self.rest[1..].starts_with(['+', '>']) {
            2
        } else {
            1
        };
        self.token(E::Continuation, len);
    }

    fn flags(&mut self) {
        let start = self.pos();
        if !self.eat(b'(') {
            return;
        }
        while self.name(N::Flag).is_some() && self.eat(b',') {}
        self.eat(b')');
        self.emit(E::Flags, (start..self.last).into());
    }

    fn versions(&mut self) {
        loop {
            let start = self.pos();
            if matches!(self.byte(), b'>' | b'<') {
                self.take(1);
            }
            let len = self
                .rest
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || *b == b'.')
                .count();
            if len == 0 {
                break;
            }
            self.take(len);
            self.emit(E::Version, (start..self.last).into());
            if !self.eat(b',') {
                break;
            }
        }
    }

    fn cast(&mut self, variable: bool) {
        let name = if variable {
            self.name(N::Cast)
        } else {
            self.name(N::Other);
            None
        };
        loop {
            let mode = match self.byte() {
                b'+' => Cast::Add,
                b'-' => Cast::Remove,
                _ => Cast::Replace,
            };
            let start = if mode == Cast::Replace {
                self.last
            } else {
                self.token(E::CastOperator, 1).start
            };
            if self.rest.is_empty() {
                break;
            }
            let line_end = self.end;
            if !self.eat(b'?') {
                self.apply(name.map_or(To::Discard, |span| To::Cast(span, mode)));
            }
            if name.is_some() && self.last > start {
                // Continuation lines have their own comment backgrounds.
                self.emit(E::CastBlock, (start..self.last.min(line_end)).into());
            }
            if !variable && self.word() == "else" {
                self.take(4);
            } else if !self.eat(b',') {
                break;
            }
        }
    }

    fn attributes(&mut self) {
        while self.name(N::Attribute).is_some() {
            if self.eat(b'(') {
                loop {
                    self.eat(b'-');
                    match self.byte() {
                        b'\'' | b'"' => {
                            self.quoted(E::LiteralString);
                        }
                        b'0'..=b'9' => self.number(),
                        _ => match self.word() {
                            "nil" => {
                                self.token(E::Nil, 3);
                            }
                            "true" | "false" => {
                                self.token(E::Boolean, self.word().len());
                            }
                            _ => {
                                self.name(N::Other);
                            }
                        },
                    }
                    if !self.eat(b',') {
                        break;
                    }
                }
                self.eat(b')');
            }
            if !self.eat(b',') {
                break;
            }
        }
        self.eat(b']');
    }
}
