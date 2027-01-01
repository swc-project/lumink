//! Probe only the type prefix and the following identifier. This gives
//! the scanner enough information to start a method scope at its modifiers.

use super::*;

impl<S: Sink<Part>> Scanner<'_, '_, S> {
    pub(super) fn declaration(&mut self) -> bool {
        let mut start = self.at;
        let mut constant = (false, false);
        while let Some((_, end)) = self.modifier(start) {
            let word = &self.src[start..end];
            constant.0 |= word.eq_ignore_ascii_case("static");
            constant.1 |= word.eq_ignore_ascii_case("final");
            start = self.space(end);
        }
        // A generic method can put a list of type parameters before its
        // return type. Keep that prefix in the method's outer scope.
        let modifiers_end = start;
        if self.lang == JavaFamily::Java
            && self.byte(start) == b'<'
            && let Some(end) = self.angles_end(start)
        {
            start = self.space(end);
        }
        if !self.starts_name(start) {
            if modifiers_end == self.at {
                return false;
            }
            self.modifiers(modifiers_end);
            return true;
        }
        let end = self.name_end(start);
        let next = self.space(end);
        let mut buf = [0; 24];
        let key = self.lang.key(&self.src[start..end], &mut buf);
        let item = match key {
            "class" => Some(Item::Class),
            "interface" => Some(Item::Interface),
            "enum" => Some(Item::Enum),
            "record" if self.lang == JavaFamily::Java => Some(Item::Record),
            "module" if self.lang == JavaFamily::Java => Some(Item::Module),
            "trigger" if self.lang == JavaFamily::Apex => Some(Item::Trigger),
            _ => None,
        };
        if let Some(item) = item
            && start == modifiers_end
            && self.starts_name(next)
        {
            self.sink.open(Part::Item(item), self.at);
            self.modifiers(start);
            self.type_header(item, end, next);
            return true;
        }

        let group = self.group();
        let compact = group == Group::Body(Item::Record)
            && self.byte(next) == b'{'
            && self.records.last().copied() == Some(&self.src[start..end]);
        let constructor = compact || group.member() && self.byte(next) == b'(';
        let type_end = if constructor {
            start
        } else {
            self.type_end(end)
        };
        let name = self.space(type_end);
        if !self.starts_name(name) {
            if self.at < modifiers_end {
                self.modifiers(modifiers_end);
                self.statement = true;
                return true;
            }
            return false;
        }
        let name_end = self.name_end(name);
        let tail = self.space(name_end);
        if compact || !group.parameters() && self.byte(tail) == b'(' {
            self.sink.open(Part::Item(Item::Method), self.at);
            self.groups.push(Group::Header(Item::Method));
            self.modifiers(modifiers_end);
            self.ty(start, None);
            let role = if constructor {
                Part::Constructor
            } else {
                self.sink.token(Part::ReturnType, start..type_end);
                self.ty(type_end, None);
                Part::Method
            };
            self.sink.open(Part::Params(Params::Method), name);
            self.at = name;
            self.name(role, name_end);
            if compact {
                self.sink.close(name_end);
            } else {
                self.params(Params::Method, tail);
            }
        } else {
            self.modifiers(modifiers_end);
            self.ty(start, None);
            if !group.parameters() {
                self.sink.token(Part::Definition(key == "var"), start..tail);
            }
            self.ty(type_end, None);
            self.at = name;
            let role = match group {
                Group::Params(Params::Method | Params::Catch) => {
                    if self.lang == JavaFamily::Apex {
                        self.sink.token(Part::MethodParameter, name..name_end);
                    }
                    Part::Parameter
                }
                Group::Params(Params::Record) => Part::Component,
                _ if group.member() => {
                    if self.lang == JavaFamily::Apex && constant == (true, true) {
                        self.sink.token(Part::Constant, name..name_end);
                    }
                    if self.lang == JavaFamily::Apex && self.byte(tail) == b'{' {
                        Part::Property
                    } else {
                        Part::Field
                    }
                }
                _ => Part::Local,
            };
            self.name(role, name_end);
        }
        true
    }

    fn modifier(&self, at: usize) -> Option<(Part, usize)> {
        if !self.starts_name(at) {
            return None;
        }
        let end = self.name_end(at);
        let mut buf = [0; 24];
        let key = self.lang.key(&self.src[at..end], &mut buf);
        let java = self.lang == JavaFamily::Java;
        match key {
            "public" | "private" | "protected" | "static" | "final" | "abstract" | "transient" => {
                Some((Part::Modifier, end))
            }
            "synchronized" | "native" | "strictfp" | "volatile" if java => {
                Some((Part::Modifier, end))
            }
            "non"
                if java
                    && self.b[end..].starts_with(b"-sealed")
                    && self.byte(end + 7).is_ascii_whitespace() =>
            {
                Some((Part::Modifier, end + 7))
            }
            "sealed" | "open" if java && self.starts_name(self.space(end)) => {
                Some((Part::Modifier, end))
            }
            "global" | "override" | "virtual" | "testmethod" | "webservice" if !java => {
                Some((Part::Modifier, end))
            }
            "with" | "without" | "inherited" if !java => {
                let next = self.space(end);
                let tail = self.name_end(next);
                self.src[next..tail]
                    .eq_ignore_ascii_case("sharing")
                    .then_some((Part::Sharing, tail))
            }
            _ => None,
        }
    }

    fn modifiers(&mut self, until: usize) {
        while self.at < until {
            let Some((part, end)) = self.modifier(self.at) else {
                break;
            };
            if self.lang == JavaFamily::Apex {
                self.sink.token(Part::MemberModifier, self.at..end);
            }
            self.emit(part, end);
            self.at = self.space(end);
        }
    }

    fn type_header(&mut self, item: Item, keyword_end: usize, name: usize) {
        self.groups.push(Group::Header(item));
        let name_end = self.name_end(name);
        match item {
            Item::Class | Item::Interface | Item::AnnotationType => {
                self.sink.token(Part::ClassIdentifier, self.at..name_end)
            }
            Item::Record => {
                self.records.push(&self.src[name..name_end]);
                self.sink.open(Part::RecordHeader, self.at);
            }
            _ => {}
        }
        self.emit(Part::ItemKeyword(item), keyword_end);
        self.at = name;
        self.name(Part::ItemName(item), name_end);
        let tail = self.space(name_end);
        if self.byte(tail) == b'<'
            && let Some(end) = self.angles_end(tail)
        {
            self.at = tail;
            self.ty(end, None);
        }
    }

    // Limit speculative scans on incomplete or ambiguous expressions. A
    // failed probe leaves '<' and '>' available to the operator scanner.
    fn angles_end(&self, start: usize) -> Option<usize> {
        let mut depth = 0;
        for (index, &b) in self.b[start..].iter().take(1024).enumerate() {
            match b {
                b'<' => depth += 1,
                b'>' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(start + index + 1);
                    }
                }
                b';' | b'{' | b'}' | b'(' | b')' | b'=' | b'"' | b'\'' | b'/' => break,
                _ => {}
            }
        }
        None
    }

    fn type_end(&self, mut end: usize) -> usize {
        loop {
            let next = self.space(end);
            match self.byte(next) {
                b'<' => {
                    let Some(tail) = self.angles_end(next) else {
                        break;
                    };
                    end = tail;
                }
                b'.' if self.b[next..].starts_with(b"...") => return next + 3,
                b'.' if self.starts_name(self.space(next + 1)) => {
                    end = self.name_end(self.space(next + 1));
                }
                b'[' if self.byte(self.space(next + 1)) == b']' => {
                    end = self.space(next + 1) + 1;
                }
                _ => break,
            }
        }
        end
    }

    fn ty(&mut self, end: usize, inheritance: Option<Inheritance>) {
        let mut depth = 0usize;
        while self.at < end {
            let at = self.at;
            let (part, tail) = match self.b[at] {
                ch if ch.is_ascii_whitespace() => {
                    self.at = self.space(at);
                    continue;
                }
                ch @ (b'<' | b'>') => {
                    depth = if ch == b'<' {
                        depth + 1
                    } else {
                        depth.saturating_sub(1)
                    };
                    if self.lang == JavaFamily::Java {
                        self.sink.token(Part::ComparisonMark, at..at + 1);
                    }
                    (Part::Angle(ch == b'<'), at + 1)
                }
                b'.' if self.b[at..].starts_with(b"...") => (Part::Varargs, at + 3),
                b'.' => (Part::Dot, at + 1),
                b',' => (Part::Comma, at + 1),
                b'?' => (Part::GenericWildcard, at + 1),
                b'[' | b']' => (Part::Square(self.b[at] == b'['), at + 1),
                b'&' => (Part::Op(Op::Bitwise), at + 1),
                _ if self.starts_name(at) => {
                    let tail = self.name_end(at);
                    let next = self.byte(self.space(tail));
                    let mut buf = [0; 24];
                    let word = self.lang.key(&self.src[at..tail], &mut buf);
                    let part = match (self.lang, word) {
                        (_, "extends") => Part::InheritWord(Inheritance::Extends),
                        (JavaFamily::Java, "super") => Part::Word(Word::Super),
                        (JavaFamily::Java, "var") => {
                            self.sink.token(Part::TypeReference, at..tail);
                            Part::Inferred
                        }
                        (
                            JavaFamily::Java,
                            "int" | "boolean" | "char" | "short" | "long" | "float" | "double"
                            | "byte" | "void",
                        ) => {
                            if next == b'[' {
                                Part::PrimitiveArray
                            } else {
                                Part::Primitive
                            }
                        }
                        (JavaFamily::Apex, "void") => Part::Primitive,
                        // The Apex query distinguishes the primitive spelling
                        // from the Boolean identifier. Both bind as keyword.type.
                        (JavaFamily::Apex, "boolean") if &self.src[at..tail] == "boolean" => {
                            Part::Primitive
                        }
                        (
                            JavaFamily::Apex,
                            "boolean" | "blob" | "date" | "decimal" | "double" | "id" | "integer"
                            | "long" | "string" | "time",
                        ) => Part::Builtin,
                        _ if depth > 0 => Part::Generic,
                        _ if inheritance.is_some() => Part::Base(inheritance.unwrap()),
                        _ if next == b'[' => Part::ObjectArray,
                        _ => Part::Type,
                    };
                    if self.lang == JavaFamily::Apex && matches!(next, b'<' | b'[') {
                        self.sink.token(Part::TypeReference, at..tail);
                    }
                    (part, tail)
                }
                _ => {
                    self.at = ascii::next_char(self.src, at);
                    continue;
                }
            };
            self.emit(part, tail);
        }
    }

    pub(super) fn inheritance(&mut self, word: &str, end: usize) -> bool {
        let kind = match word {
            "extends" => Inheritance::Extends,
            "implements" => Inheritance::Implements,
            "permits" => Inheritance::Permits,
            "throws" => Inheritance::Throws,
            _ => return false,
        };
        self.sink.open(Part::Inheritance(kind), self.at);
        self.emit(Part::InheritWord(kind), end);
        while self.starts_name(self.space(self.at)) {
            self.at = self.space(self.at);
            let end = self.type_end(self.name_end(self.at));
            self.ty(end, Some(kind));
            let comma = self.space(end);
            if self.byte(comma) != b',' {
                break;
            }
            self.at = comma;
            self.emit(Part::Comma, comma + 1);
        }
        self.sink.close(self.space(self.at));
        true
    }

    pub(super) fn object(&mut self, new: bool) {
        let end = self.type_end(self.name_end(self.at));
        let next = self.space(end);
        if new && self.byte(next) == b'(' && self.name_end(self.at) == end {
            self.sink.open(Part::Params(Params::FunctionCall), self.at);
            self.sink.token(Part::TypeReference, self.at..end);
            self.emit(Part::Object, end);
            self.params(Params::FunctionCall, next);
        } else {
            self.ty(end, None);
        }
    }

    pub(super) fn annotation(&mut self) -> bool {
        let at = self.at;
        if !self.starts_name(at + 1) {
            return false;
        }
        let name = at + 1;
        let end = self.name_end(name);
        let next = self.space(end);
        if self.lang == JavaFamily::Java
            && self.groups.len() < MAX_DEPTH
            && &self.src[name..end] == "interface"
            && self.starts_name(next)
        {
            self.sink.open(Part::Item(Item::AnnotationType), at);
            self.type_header(Item::AnnotationType, end, next);
            return true;
        }
        let call = self.byte(next) == b'(';
        if self.lang == JavaFamily::Java {
            self.sink.open(Part::Annotation, at);
            self.emit(Part::At, name);
            self.name(Part::AnnotationName, end);
            if !call {
                self.sink.close(end);
            }
        } else {
            self.sink.token(Part::Annotation, at..end);
            self.emit(Part::At, name);
            let mut buf = [0; 24];
            let key = self.lang.key(&self.src[name..end], &mut buf);
            if matches!(
                key,
                "auraenabled"
                    | "deprecated"
                    | "future"
                    | "integrationtest"
                    | "invocablemethod"
                    | "invocablevariable"
                    | "istest"
                    | "jsonaccess"
                    | "namespaceaccessible"
                    | "readonly"
                    | "remoteaction"
                    | "suppresswarnings"
                    | "teardown"
                    | "testsetup"
                    | "testvisible"
                    | "restresource"
                    | "httpdelete"
                    | "httpget"
                    | "httppatch"
                    | "httppost"
                    | "httpput"
            ) {
                self.sink.token(Part::KnownAt, at..name);
                self.emit(Part::AnnotationName, end);
            }
            self.at = end;
            if call {
                self.sink.open(Part::Params(Params::Annotation), next);
            }
        }
        if call {
            self.params(Params::Annotation, next);
        }
        true
    }

    pub(super) fn directive(&mut self, import: bool, end: usize) {
        self.sink.open(Part::Directive(import), self.at);
        self.emit(Part::DirectiveWord(import), end);
        self.at = self.space(end);
        if import
            && self.b[self.at..].starts_with(b"static")
            && self.byte(self.at + 6).is_ascii_whitespace()
        {
            self.emit(Part::Modifier, self.at + 6);
            self.at = self.space(self.at);
        }
        self.sink.open(Part::Path(import), self.at);
        while self.starts_name(self.at) {
            let start = self.at;
            let end = self.name_end(start);
            self.emit(Part::Identifier, end);
            if self.b[start].is_ascii_uppercase() {
                self.sink.token(Part::TypeReference, start..end);
            }
            if self.byte(end) != b'.' {
                break;
            }
            self.emit(Part::PathDot, end + 1);
            if self.byte(self.at) == b'*' {
                self.emit(Part::Wildcard, self.at + 1);
                break;
            }
        }
        self.sink.close(self.at);
        if self.byte(self.at) == b';' {
            self.emit(Part::Semi, self.at + 1);
        }
        self.sink.close(self.at);
        self.statement = true;
    }
}
