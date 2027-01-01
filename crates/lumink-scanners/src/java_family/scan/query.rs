//! Trigger phrases and bracketed Apex queries retain their own boundaries.
//! Query keywords have no special meaning in ordinary Apex expressions.

use super::*;

impl<S: Sink<Part>> Scanner<'_, '_, S> {
    pub(super) fn trigger(&mut self, key: &str, end: usize, next: usize) -> bool {
        match (self.group(), key) {
            (Group::Header(Item::Trigger), "on") => {
                self.emit(Part::TriggerOn, end);
                if self.starts_name(next) {
                    self.at = next;
                    self.emit(Part::Type, self.name_end(next));
                }
            }
            (Group::Params(Params::Trigger), "before" | "after") => {
                let event = self.name_end(next);
                self.sink.token(Part::TriggerEvent, self.at..event);
                self.emit(
                    if key == "before" {
                        Part::Before
                    } else {
                        Part::After
                    },
                    end,
                );
                self.at = next;
                self.emit(Part::EventVerb, event);
            }
            _ => return false,
        }
        true
    }

    pub(super) fn query(&mut self) {
        let start = self.space(self.at);
        if !self.src[start..self.name_end(start)].eq_ignore_ascii_case("select") {
            return;
        }
        self.at = start;
        let mut object = false;
        let mut binding = false;
        let mut depth = 0usize;
        while self.at < self.b.len() {
            let at = self.at;
            let ch = self.b[at];
            match ch {
                b']' if depth == 0 => break,
                b';' | b'}' => break,
                b'[' => {
                    depth += 1;
                    self.emit(Part::Square(true), at + 1);
                }
                b']' => {
                    depth -= 1;
                    self.emit(Part::Square(false), at + 1);
                }
                b'/' if self.comment() => {}
                b'\'' | b'"' => self.string(),
                b'0'..=b'9' => self.number(),
                ch if ch.is_ascii_whitespace() => self.at = self.space(at),
                ch @ (b',' | b'.' | b':' | b'(' | b')') => {
                    let part = match ch {
                        b'(' => Part::Left(Params::Plain),
                        b')' => Part::Right(Params::Plain),
                        b',' => Part::Comma,
                        b'.' => Part::Dot,
                        _ => Part::Op(Op::Colon),
                    };
                    self.emit(part, at + 1);
                    self.sink.token(Part::Query(Query::Punctuation), at..at + 1);
                    binding = ch == b':';
                }
                _ if self.starts_name(at) => {
                    let mut end = self.name_end(at);
                    let part = if binding {
                        Part::Query(Query::Binding)
                    } else if object {
                        Part::Query(Query::Object)
                    } else {
                        self.query_word(&mut end)
                    };
                    object = matches!(part, Part::Query(Query::From));
                    binding = false;
                    self.emit(part, end);
                }
                _ => self.operator(),
            }
        }
    }

    fn query_word(&self, end: &mut usize) -> Part {
        let next = self.space(*end);
        let mut buf = [0; 24];
        let word = self.lang.key(&self.src[self.at..*end], &mut buf);
        let kind = match word {
            "select" => Query::Select,
            "from" => Query::From,
            "where" => Query::Where,
            "asc" => Query::Asc,
            "desc" => Query::Desc,
            "using" => Query::Using,
            "order" | "group" | "nulls" | "not" => {
                let tail = self.name_end(next);
                let mut second = [0; 24];
                let next_word = self.lang.key(&self.src[next..tail], &mut second);
                let kind = match (word, next_word) {
                    ("order", "by") => Query::OrderBy,
                    ("group", "by") => Query::Other,
                    ("nulls", "first") => Query::NullsFirst,
                    ("nulls", "last") => Query::NullsLast,
                    ("not", "in") => Query::Operator,
                    ("not", _) => return Part::Query(Query::Operator),
                    _ => return Part::Query(Query::Field),
                };
                *end = tail;
                kind
            }
            "like" | "and" | "or" | "in" | "includes" | "excludes" => Query::Operator,
            "having" | "limit" | "offset" | "as" | "for" | "update" | "with" | "scope"
            | "typeof" | "when" | "then" | "else" | "end" | "all" | "fields" => Query::Other,
            "true" => return Part::Word(Word::True),
            "false" => return Part::Word(Word::False),
            "null" => return Part::Word(Word::Null),
            _ if self.byte(next) == b'(' => Query::Function,
            _ => Query::Field,
        };
        Part::Query(kind)
    }
}
