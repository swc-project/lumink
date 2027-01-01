//! One forward cursor. Declaration lookahead is restricted to statement
//! boundaries. The group stack records only the delimiters still in flight.

mod declarations;
mod literals;
mod query;

use super::*;
use crate::{ascii, code};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    File,
    Header(Item),
    Body(Item),
    EnumMembers,
    Block,
    Params(Params),
}

impl Group {
    fn member(self) -> bool {
        matches!(
            self,
            Self::Body(
                Item::Class | Item::Interface | Item::AnnotationType | Item::Record | Item::Enum
            )
        )
    }

    fn parameters(self) -> bool {
        matches!(
            self,
            Self::Params(Params::Method | Params::Record | Params::Catch)
        )
    }
}

const MAX_DEPTH: usize = 128;

struct Scanner<'s, 'out, S> {
    lang: JavaFamily,
    src: &'s str,
    b: &'s [u8],
    at: usize,
    statement: bool,
    pattern: bool,
    groups: Vec<Group>,
    records: Vec<&'s str>,
    sink: &'out mut S,
}

pub(super) fn scan(lang: JavaFamily, src: &str, sink: &mut impl Sink<Part>) {
    let mut scanner = Scanner {
        lang,
        src,
        b: src.as_bytes(),
        at: 0,
        statement: true,
        pattern: false,
        groups: Vec::new(),
        records: Vec::new(),
        sink,
    };
    while scanner.at < src.len() {
        let before = scanner.at;
        scanner.next();
        debug_assert!(scanner.at > before);
    }
    while !scanner.groups.is_empty() {
        scanner.leave(false);
    }
}

impl JavaFamily {
    // All keyword checks use borrowed slices. Only Apex needs a scratch
    // buffer, bounded by the longest word in the dialect's vocabulary.
    fn key<'a>(self, word: &'a str, buf: &'a mut [u8; 24]) -> &'a str {
        match self {
            Self::Java => word,
            Self::Apex => ascii::lowercase(word, buf).unwrap_or(""),
        }
    }
}

impl<'s, S: Sink<Part>> Scanner<'s, '_, S> {
    fn group(&self) -> Group {
        self.groups.last().copied().unwrap_or(Group::File)
    }

    #[inline]
    fn byte(&self, at: usize) -> u8 {
        self.b.get(at).copied().unwrap_or_default()
    }

    #[inline]
    fn space(&self, mut at: usize) -> usize {
        while self.byte(at).is_ascii_whitespace() {
            at += 1;
        }
        at
    }

    fn starts_name(&self, at: usize) -> bool {
        let ch = self.byte(at);
        ch.is_ascii_alphabetic()
            || matches!(ch, b'_' | b'$')
            || !ch.is_ascii() && self.src[at..].starts_with(unicode_ident::is_xid_start)
    }

    fn name_end(&self, at: usize) -> usize {
        code::ident_end(self.src, at, b"$")
    }

    #[inline]
    fn emit(&mut self, part: Part, end: usize) {
        self.sink.token(part, self.at..end);
        self.at = end;
    }

    // Java highlights identifiers independently of more specific roles.
    // Keep both captures and the separate all-caps convention in order.
    fn name(&mut self, part: Part, end: usize) {
        let range = self.at..end;
        let word = &self.b[range.clone()];
        let constant = word
            .first()
            .is_some_and(|ch| ch.is_ascii_uppercase() || matches!(ch, b'_' | b'$'))
            && word.iter().all(|ch| {
                ch.is_ascii_uppercase() || ch.is_ascii_digit() || matches!(ch, b'_' | b'$')
            });
        if self.lang == JavaFamily::Java {
            self.sink.token(Part::Identifier, range.clone());
        } else if constant && word.len() >= 2 && word.iter().any(u8::is_ascii_uppercase) {
            self.sink.token(Part::Constant, range.clone());
        }
        self.emit(part, end);
        if self.lang == JavaFamily::Java && constant {
            self.sink.token(Part::Constant, range);
        }
    }

    fn next(&mut self) {
        let at = self.at;
        let c = self.b[at];
        if c.is_ascii_whitespace() {
            self.at = self.space(at + 1);
            return;
        }
        if c == b'/' && self.comment() {
            return;
        }
        if c == b'@' && self.annotation() {
            return;
        }

        let statement = std::mem::take(&mut self.statement) && self.groups.len() < MAX_DEPTH;
        match c {
            b'\'' | b'"' => self.string(),
            b'0'..=b'9' => self.number(),
            b'.' if self.byte(at + 1).is_ascii_digit() => self.number(),
            b'.' => self.member(at + 1, Part::Dot),
            b'?' if self.lang == JavaFamily::Apex && self.byte(at + 1) == b'.' => {
                self.member(at + 2, Part::Op(Op::SafeNavigation));
            }
            b'(' => {
                let kind = match self.group() {
                    Group::Header(Item::Record) => {
                        self.sink.open(Part::Params(Params::Record), at);
                        Params::Record
                    }
                    Group::Header(Item::Trigger) => Params::Trigger,
                    _ => Params::Plain,
                };
                self.params(kind, at);
            }
            b'{' => self.begin_body(),
            b')' => {
                if matches!(self.group(), Group::Params(_)) {
                    self.leave(true);
                } else {
                    self.emit(Part::Right(Params::Plain), at + 1);
                }
            }
            b'}' => {
                while matches!(self.group(), Group::Params(_) | Group::Header(_)) {
                    self.leave(false);
                }
                if self.groups.is_empty() {
                    self.emit(Part::Close(None), at + 1);
                } else {
                    self.leave(true);
                }
                self.statement = true;
            }
            b'[' => {
                self.emit(Part::Square(true), at + 1);
                if self.lang == JavaFamily::Apex {
                    self.query();
                }
            }
            b']' => self.emit(Part::Square(false), at + 1),
            b',' => {
                self.emit(Part::Comma, at + 1);
                self.statement = self.group().parameters() || self.group() == Group::EnumMembers;
            }
            b';' => {
                while matches!(self.group(), Group::Params(kind) if kind != Params::For) {
                    self.leave(false);
                }
                if matches!(self.group(), Group::Header(_)) {
                    self.leave(false);
                } else if self.group() == Group::EnumMembers {
                    *self.groups.last_mut().unwrap() = Group::Body(Item::Enum);
                }
                self.emit(Part::Semi, at + 1);
                self.pattern = false;
                self.statement = true;
            }
            b'<' if statement && self.declaration() => {}
            _ if self.starts_name(at) => self.word(statement),
            _ => self.operator(),
        }
    }

    fn params(&mut self, kind: Params, open: usize) {
        self.at = open;
        self.emit(Part::Left(kind), open + 1);
        self.statement = matches!(
            kind,
            Params::For | Params::Method | Params::Record | Params::Catch
        );
        if kind == Params::Catch {
            self.sink.open(Part::Params(kind), self.at);
        }
        self.groups.push(Group::Params(kind));
        self.limit_nesting();
    }

    fn begin_body(&mut self) {
        self.pattern = false;
        self.statement = true;
        if let Group::Header(item) = self.group() {
            if item == Item::Record {
                self.sink.close(self.at);
                self.sink.open(Part::Body(item), self.at);
            }
            self.emit(Part::Open(Some(item)), self.at + 1);
            if item != Item::Record {
                self.sink.open(Part::Body(item), self.at);
            }
            *self.groups.last_mut().unwrap() = if item == Item::Enum {
                Group::EnumMembers
            } else {
                Group::Body(item)
            };
        } else {
            self.emit(Part::Open(None), self.at + 1);
            self.groups.push(Group::Block);
        }
        self.limit_nesting();
    }

    // At excessive depth consume the innermost group without allocating
    // more frames. Resume normal highlighting at its closing delimiter.
    fn limit_nesting(&mut self) {
        if self.groups.len() < MAX_DEPTH {
            return;
        }
        let (open, close) = if matches!(self.group(), Group::Params(_)) {
            (b'(', b')')
        } else {
            (b'{', b'}')
        };
        let mut depth = 1usize;
        while self.at < self.b.len() {
            let ch = self.b[self.at];
            match ch {
                ch if ch == open => depth += 1,
                ch if ch == close && depth == 1 => {
                    self.leave(true);
                    return;
                }
                ch if ch == close => depth -= 1,
                b'\'' | b'"' => {
                    self.at = code::quoted_end(self.src, self.at);
                    continue;
                }
                b'/' if self.comment() => continue,
                _ => {}
            }
            self.at += 1;
        }
    }

    fn leave(&mut self, matched: bool) {
        let group = self.groups.pop().unwrap();
        if matches!(
            group,
            Group::Header(Item::Record) | Group::Body(Item::Record)
        ) {
            self.records.pop();
        }
        match group {
            Group::Header(item) => {
                if item == Item::Record {
                    self.sink.close(self.at);
                }
                self.sink.close(self.at);
            }
            group @ (Group::Body(_) | Group::EnumMembers) => {
                let item = if let Group::Body(item) = group {
                    item
                } else {
                    Item::Enum
                };
                self.sink.close(self.at);
                if matched {
                    self.emit(Part::Close(Some(item)), self.at + 1);
                }
                self.sink.close(self.at);
            }
            Group::Params(kind) => {
                if kind == Params::Catch {
                    self.sink.close(self.at);
                }
                if matched {
                    self.emit(Part::Right(kind), self.at + 1);
                }
                if !matches!(
                    kind,
                    Params::Plain | Params::For | Params::Trigger | Params::Catch
                ) {
                    self.sink.close(self.at);
                }
                self.statement = kind == Params::Annotation;
            }
            Group::Block => {
                if matched {
                    self.emit(Part::Close(None), self.at + 1);
                }
            }
            Group::File => unreachable!(),
        }
    }

    fn word(&mut self, statement: bool) {
        let at = self.at;
        let end = self.name_end(at);
        let next = self.space(end);
        let raw = &self.src[at..end];
        let mut buf = [0; 24];
        let key = self.lang.key(raw, &mut buf);
        let group = self.group();

        if group == Group::EnumMembers && statement {
            self.name(Part::EnumMember, end);
            return;
        }
        if self.lang == JavaFamily::Apex && self.trigger(key, end, next) {
            return;
        }
        if self.lang == JavaFamily::Java && matches!(key, "package" | "import") {
            self.directive(key == "import", end);
            return;
        }
        if matches!(group, Group::Header(_)) && self.inheritance(key, end) {
            return;
        }
        if group == Group::Params(Params::Annotation) && self.byte(next) == b'=' {
            self.name(Part::AnnotationKey, end);
            return;
        }
        if let Some(word) = self.keyword(key, next, statement) {
            if self.lang == JavaFamily::Java && self.groups.len() < MAX_DEPTH {
                let clause = match (word, self.byte(next)) {
                    (Word::Try, b'{') => Some(Item::Try),
                    (Word::Catch, b'(') => Some(Item::Catch),
                    (Word::Finally, b'{') => Some(Item::Finally),
                    _ => None,
                };
                if let Some(item) = clause {
                    self.sink.open(Part::Item(item), at);
                    self.groups.push(Group::Header(item));
                }
            }
            self.emit(Part::Word(word), end);
            match word {
                Word::Case => {
                    self.pattern = true;
                    self.statement = true;
                }
                Word::For | Word::Catch if self.byte(next) == b'(' => {
                    let kind = if self.group() == Group::Header(Item::Catch) {
                        Params::Catch
                    } else {
                        Params::For
                    };
                    self.params(kind, next);
                }
                Word::New | Word::Instanceof if self.starts_name(next) => {
                    self.at = next;
                    self.object(word == Word::New);
                }
                Word::Dml if self.starts_name(next) => {
                    let tail = self.name_end(next);
                    if !self.src[next..tail].eq_ignore_ascii_case("new") {
                        self.at = next;
                        self.emit(Part::Local, tail);
                    }
                }
                _ => {}
            }
            return;
        }
        if statement && self.declaration() {
            return;
        }
        if self.byte(next) == b'(' {
            self.sink.open(Part::Params(Params::FunctionCall), at);
            self.name(Part::Method, end);
            self.params(Params::FunctionCall, next);
            return;
        }
        if self.byte(next) == b'.' || self.b[next..].starts_with(b"?.") {
            let part = match (self.lang, key) {
                (JavaFamily::Apex, "system") => Part::System,
                (JavaFamily::Apex, "trigger") => Part::TriggerType,
                _ => Part::Receiver,
            };
            let member = self.space(next + 1);
            let class_literal = self.lang == JavaFamily::Java
                && self.b[member..].starts_with(b"class")
                && self.name_end(member) == member + 5;
            if class_literal {
                self.emit(part, end);
            } else {
                self.name(part, end);
            }
            if class_literal
                || self.b[at].is_ascii_uppercase() && !matches!(part, Part::TriggerType)
            {
                self.sink.token(Part::TypeReference, at..end);
            }
            if matches!(part, Part::System | Part::TriggerType) {
                self.at = next;
                self.special_member(part);
            }
        } else if statement && self.byte(next) == b':' && self.byte(next + 1) != b':' {
            self.name(Part::Label, end);
        } else {
            self.name(Part::Variable, end);
            if self.lang == JavaFamily::Java {
                if self.b[next..].starts_with(b"::") && self.b[at].is_ascii_uppercase() {
                    self.sink.token(Part::TypeReference, at..end);
                } else if self.b[next..].starts_with(b"->") && !self.pattern {
                    self.sink.token(Part::Identifier, at..end);
                }
            }
        }
    }

    fn member(&mut self, after_dot: usize, dot: Part) {
        let start = self.space(after_dot);
        if !self.starts_name(start) {
            self.emit(dot, after_dot);
            return;
        }
        let end = self.name_end(start);
        let next = self.space(end);
        let call = self.byte(next) == b'(';
        if call {
            self.sink.open(Part::Params(Params::MemberCall), self.at);
        }
        self.emit(dot, after_dot);
        self.at = start;
        if call {
            self.name(Part::Method, end);
            self.params(Params::MemberCall, next);
        } else {
            match (self.lang, &self.src[start..end]) {
                (JavaFamily::Java, "class") => self.emit(Part::ClassLiteral, end),
                (JavaFamily::Java, "this") => self.emit(Part::Word(Word::This), end),
                (JavaFamily::Java, "super") => self.emit(Part::Word(Word::Super), end),
                _ => self.name(Part::Member, end),
            }
        }
    }

    fn special_member(&mut self, receiver: Part) {
        if self.byte(self.at) != b'.' {
            return;
        }
        self.emit(Part::Dot, self.at + 1);
        self.at = self.space(self.at);
        if self.starts_name(self.at) {
            let end = self.name_end(self.at);
            let part = match receiver {
                Part::System => Part::SystemMethod,
                _ => Part::TriggerProperty,
            };
            self.emit(part, end);
        }
    }

    fn keyword(&self, key: &str, next: usize, statement: bool) -> Option<Word> {
        use Word::*;
        let java = self.lang == JavaFamily::Java;
        Some(match key {
            "if" => If,
            "else" => Else,
            "for" => For,
            "while" => While,
            "do" => Do,
            "switch" => Switch,
            "case" => Case,
            "default" => Default,
            "continue" => Continue,
            "break" => Break,
            "throw" => Throw,
            "return" => Return,
            "new" => New,
            "try" => Try,
            "catch" => Catch,
            "finally" => Finally,
            "instanceof" => Instanceof,
            "this" => This,
            "super" => Super,
            "null" => Null,
            "true" => True,
            "false" => False,
            "assert" if java => Assert,
            "yield" if java && statement && !matches!(self.byte(next), b'(' | b'=' | b'.') => Yield,
            "when" if self.pattern || !java && statement => When,
            "requires" | "exports" | "opens" | "uses" | "provides" | "to" | "with"
            | "transitive"
                if self.group() == Group::Body(Item::Module) =>
            {
                Module
            }
            "on" if !java => On,
            "get" if !java && matches!(self.byte(next), b';' | b'{') => Get,
            "set" if !java && matches!(self.byte(next), b';' | b'{') => Set,
            "insert" | "update" | "delete" | "upsert" | "undelete" | "merge"
                if !java && self.starts_name(next) =>
            {
                Dml
            }
            _ => return None,
        })
    }

    fn operator(&mut self) {
        use Op::*;
        let at = self.at;
        let (op, len) = match &self.b[at..] {
            [b'>', b'>', b'>', b'=', ..] => (BitwiseAssign, 4),
            [b'>', b'>', b'=', ..] | [b'<', b'<', b'=', ..] => (BitwiseAssign, 3),
            [b'>', b'>', b'>', ..] => (Shift, 3),
            [b'=' | b'!', b'=', b'=', ..] if self.lang == JavaFamily::Apex => (Equal, 3),
            [b'=' | b'!', b'=', ..] => (Equal, 2),
            [b'>' | b'<', b'=', ..] => (Relational, 2),
            [b'>', b'>', ..] | [b'<', b'<', ..] => (Shift, 2),
            [b'&', b'&', ..] | [b'|', b'|', ..] => (Logical, 2),
            [b'+', b'+', ..] => (Inc, 2),
            [b'-', b'-', ..] => (Dec, 2),
            [b'+' | b'-' | b'/' | b'*' | b'%', b'=', ..] => (ArithmeticAssign, 2),
            [b'&' | b'|' | b'^', b'=', ..] => (BitwiseAssign, 2),
            [b'-' | b'=', b'>', ..] => {
                self.pattern = false;
                self.statement = true;
                (Arrow, 2)
            }
            [b':', b':', ..] => (Reference, 2),
            [b'=', ..] => (Assign, 1),
            [b'+' | b'-' | b'/' | b'*' | b'%', ..] => (Arithmetic, 1),
            [b'!', ..] => (Logical, 1),
            [b'&' | b'|' | b'^' | b'~', ..] => (Bitwise, 1),
            [b'<' | b'>', ..] => (Relational, 1),
            [b'?', ..] => (Question, 1),
            [b':', ..] if self.group() == Group::Params(Params::For) => (Iterator, 1),
            [b':', ..] => (Colon, 1),
            _ => {
                self.at = ascii::next_char(self.src, at);
                return;
            }
        };
        self.emit(Part::Op(op), at + len);
    }
}
