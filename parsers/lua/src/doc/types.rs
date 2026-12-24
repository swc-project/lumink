use super::*;
use cursor::{identifier, trim_indent};

impl Parser<'_, '_> {
    pub(super) fn reduce(&mut self, ty: Type, start: u32) {
        self.emit(E::Type(ty), (start..self.last.max(start)).into());
    }

    pub(super) fn apply(&mut self, to: To) {
        let start = self.pos();
        if self.depth == 0 && self.rest.is_empty() && self.has_alternative() {
            self.variants(start, 0);
        } else {
            self.ty(to == To::Base);
        }
        let target = if to == To::Return && self.rest.starts_with("...") {
            To::VariadicReturn
        } else {
            to
        };
        self.reduce(Type::Apply(target), start);
    }

    pub(super) fn list(&mut self, to: To) {
        loop {
            self.apply(to);
            if !self.eat(b',') {
                break;
            }
        }
    }

    // Each invocation leaves exactly one operand, even on incomplete input.
    // A flat union or chain of array suffixes never consumes call stack.
    pub(super) fn ty(&mut self, base: bool) {
        let start = self.pos();
        if self.depth >= 64 {
            self.emit(E::NestingLimit, (start..self.end).into());
            self.rest = "";
            self.last = self.end;
            self.reduce(Type::Unknown, start);
            return;
        }
        self.depth += 1;
        self.operand(base);
        let mut operands = 1;
        let mut conditional = false;
        loop {
            match self.byte() {
                b'|' | b'&' => {
                    self.eat(self.byte());
                }
                b'e' if self.word() == "extends" => {
                    conditional = true;
                    self.token(E::TypeKeyword, 7);
                }
                b'a' | b'o' if conditional && matches!(self.word(), "and" | "or") => {
                    self.token(E::TypeKeyword, self.word().len());
                }
                _ => break,
            }
            self.operand(false);
            operands += 1;
        }
        if operands > 1 {
            self.reduce(Type::Union(operands), start);
        }
        self.depth -= 1;
    }

    fn operand(&mut self, base: bool) {
        let start = self.pos();
        while self.at(b'k') && self.word() == "keyof" {
            self.token(E::TypeKeyword, 5);
        }
        self.eat(b'-');
        match self.byte() {
            b'{' => self.object(),
            b'[' => {
                self.eat(b'[');
                self.reduce(Type::Object, start);
                let mut index = 1;
                while !self.at(b']') && !self.rest.is_empty() {
                    let field = self.pos();
                    self.tuple_label();
                    self.ty(false);
                    self.reduce(Type::Member(Key::Position(index)), field);
                    if !self.eat(b',') {
                        break;
                    }
                    index += 1;
                }
                self.eat(b']');
            }
            b'(' => {
                self.eat(b'(');
                self.ty(false);
                while self.eat(b',') {
                    self.apply(To::Discard);
                }
                self.eat(b')');
            }
            b'\'' | b'"' => {
                self.quoted(E::String);
                self.reduce(Type::Unknown, start);
            }
            b'0'..=b'9' => {
                self.number();
                self.reduce(Type::Unknown, start);
            }
            _ => self.named(base),
        }
        loop {
            if self.eat(b'[') {
                if self.eat(b']') {
                    self.reduce(Type::Array, start);
                } else {
                    self.apply(To::Discard);
                    self.eat(b']');
                }
            } else if !self.eat(b'?') && (self.pos() != self.last || !self.dots()) {
                break;
            }
        }
    }

    fn tuple_label(&mut self) -> bool {
        let label = self.word();
        if !label.is_empty() && trim_indent(&self.rest[label.len()..]).starts_with(':') {
            self.token(E::Name(N::FunctionReturn), label.len());
            self.eat(b':');
            return true;
        }
        false
    }

    pub(super) fn number(&mut self) {
        let len = self
            .rest
            .bytes()
            .take_while(|b| b.is_ascii_hexdigit() || matches!(b, b'x' | b'X' | b'.'))
            .count();
        self.token(E::Number, len);
    }

    fn named(&mut self, base: bool) {
        let start = self.pos();
        let word = self.word();
        let next = trim_indent(&self.rest[word.len()..]);
        if (word.is_empty() || word.ends_with('.')) && self.rest[word.len()..].starts_with('`') {
            self.take(word.len());
            let literal = self.take_quoted();
            if self.pos() == literal.end && self.at(b'.') && !self.rest.starts_with("...") {
                self.take(1);
                self.take(self.word().len());
            }
            self.emit(E::Template(literal), (start..self.last).into());
            self.reduce(Type::Unknown, start);
            return;
        }
        match word {
            "true" | "false" => {
                self.token(E::Boolean, word.len());
                self.reduce(Type::Unknown, start);
            }
            "async" | "sync" if next.starts_with("fun") => {
                self.token(
                    if word == "async" {
                        E::Async
                    } else {
                        E::Name(N::Other)
                    },
                    word.len(),
                );
                self.function();
            }
            "fun" => self.function(),
            "infer" if !next.is_empty() => {
                self.take(5);
                self.name(N::Generic);
                self.reduce(Type::Unknown, start);
            }
            "new" if next.starts_with('(') => {
                self.take(3);
                self.ty(false);
            }
            "" => {
                if self.rest.starts_with("...") {
                    self.token(E::Name(N::Type), 3);
                }
                self.reduce(Type::Unknown, start);
            }
            _ => {
                let base = base && !next.starts_with(['[', '?', '|', '&']);
                let span = self.type_name(if base { N::Base } else { N::Type }, word);
                let table = word == "table" && self.at(b'<');
                self.emit(
                    E::Type(if table { Type::Object } else { Type::Named }),
                    span,
                );
                if self.eat(b'<') {
                    let key = if table && self.reductions {
                        index_key(self.word())
                    } else {
                        Key::Missing
                    };
                    let mut index = 0;
                    loop {
                        let arg = self.pos();
                        self.ty(false);
                        if table && index == 1 {
                            self.reduce(Type::Member(key), arg);
                        } else {
                            self.reduce(Type::Apply(To::Discard), arg);
                        }
                        index += 1;
                        if !self.eat(b',') {
                            break;
                        }
                    }
                    self.eat(b'>');
                }
            }
        }
    }

    // Adjacent dots are part of a type pack. A separated ellipsis can
    // instead be the name of a return value.
    fn type_name(&mut self, role: N, word: &str) -> Span {
        let pack = self.rest[word.len()..].starts_with("...");
        self.token(E::Name(role), word.len() + if pack { 3 } else { 0 })
    }

    pub(super) fn generics(&mut self, brackets: bool) {
        if brackets && !self.eat(b'<') {
            return;
        }
        loop {
            if self.word() == "const" {
                self.take(5);
            }
            let name = self.word();
            if name.is_empty() {
                break;
            }
            self.type_name(N::Generic, name);
            if self.word() == "extends" {
                self.token(E::TypeKeyword, 7);
                self.apply(To::Discard);
            } else if self.eat(b':') {
                self.apply(To::Discard);
            }
            if self.eat(b'=') {
                self.apply(To::Discard);
            }
            if !self.eat(b',') {
                break;
            }
        }
        if brackets {
            self.eat(b'>');
        }
    }

    fn function(&mut self) {
        let start = self.pos();
        self.token(E::Function, 3);
        self.generics(true);
        self.parameters(N::FunctionParameter);
        let (returns, variadic) = self.function_returns();
        self.reduce(Type::Function { returns, variadic }, start);
    }

    pub(super) fn parameters(&mut self, role: N) {
        if self.eat(b'(') {
            self.more();
            while !self.rest.is_empty() && !self.at(b')') {
                if self.rest.starts_with("...") {
                    self.token(E::Vararg, 3);
                } else if self.name(role).is_none() {
                    break;
                }
                self.eat(b'?');
                if self.eat(b':') {
                    self.apply(To::Discard);
                }
                if !self.eat(b',') {
                    break;
                }
                self.more();
            }
            self.more();
            self.eat(b')');
        }
    }

    fn function_returns(&mut self) -> (u32, bool) {
        if !self.eat(b':') {
            return (0, false);
        }
        let grouped = self.eat(b'(');
        let mut count = 0;
        loop {
            let variadic = self.rest.starts_with("...");
            let named = if variadic {
                let span = self.token(E::Name(N::FunctionReturn), 3);
                if self.eat(b':') {
                    self.ty(false);
                } else {
                    self.reduce(Type::Unknown, span.start);
                }
                true
            } else {
                let named = self.tuple_label();
                self.ty(false);
                named
            };
            count += 1;
            // A following field in an enclosing object is not a return.
            if !self.at(b',') || (!grouped && !named && next_field(&self.rest[1..])) {
                if grouped {
                    self.eat(b')');
                }
                return (count, variadic);
            }
            self.eat(b',');
        }
    }

    pub(super) fn key(&mut self, role: N) -> Key {
        if self.eat(b'[') {
            let key = self.word();
            let suffix = trim_indent(&self.rest[key.len()..]);
            if !key.is_empty()
                && suffix
                    .strip_prefix("in")
                    .is_some_and(|rest| rest.starts_with([' ', '\t']))
            {
                self.name(N::Generic);
                self.token(E::TypeKeyword, 2);
            }
            let first = self.events.len();
            self.apply(To::Discard);
            // Only an isolated literal denotes one specific field.
            let key = match self.events.get(first) {
                Some(Event {
                    kind: E::String | E::Number,
                    span,
                }) if span.end == self.last => Key::Literal(*span),
                _ => index_key(key),
            };
            self.eat(b']');
            key
        } else {
            self.name(role).map_or(Key::Missing, Key::Name)
        }
    }

    fn object(&mut self) {
        let start = self.pos();
        self.eat(b'{');
        self.reduce(Type::Object, start);
        loop {
            self.more();
            if self.eat(b'}') || self.rest.is_empty() {
                break;
            }
            let field = self.pos();
            let key = self.key(N::ObjectField);
            self.eat(b'?');
            if !self.eat(b':') {
                break;
            }
            self.ty(false);
            self.reduce(Type::Member(key), field);
            if !self.eat(b',') && !self.eat(b';') && !self.rest.is_empty() && !self.at(b'}') {
                break;
            }
        }
    }
}

fn next_field(rest: &str) -> bool {
    let rest = trim_indent(rest);
    let (_, suffix) = identifier(rest);
    rest.starts_with('[') || suffix.trim_start_matches(['?', ' ', '\t']).starts_with(':')
}

fn index_key(name: &str) -> Key {
    match name {
        "string" => Key::StringIndex,
        "integer" | "number" => Key::NumberIndex,
        "" => Key::Missing,
        _ => Key::AnyIndex,
    }
}
