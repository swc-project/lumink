use memchr::{memchr, memchr2};
use swc_next_simd::memchr::AsciiByteSet;

use super::lex::{self, Group, Token};
use super::{Part, Rdf};
use crate::{ascii, projection::Sink};

pub(super) fn scan(rdf: Rdf, source: &str, sink: &mut impl Sink<Part>) {
    Scanner {
        rdf,
        source,
        at: usize::from(source.starts_with('\u{feff}')) * '\u{feff}'.len_utf8(),
        sink,
    }
    .sequence(Group::Document, 0);
}

struct Scanner<'s, 'out, S> {
    rdf: Rdf,
    source: &'s str,
    at: usize,
    sink: &'out mut S,
}

#[derive(Clone, Copy, PartialEq)]
enum Position {
    Subject,
    Predicate,
    Object,
    Flat,
}

impl Group {
    fn closer(self) -> &'static [u8] {
        match self {
            Self::Document => b"",
            Self::Properties => b"]",
            Self::Collection | Self::Expression => b")",
            Self::Graph => b"}",
            Self::Triple => b">>",
            Self::Annotation => b"|}",
        }
    }

    fn mark(self, byte: u8) -> Part {
        match self {
            Self::Triple => Part::TripleMark,
            Self::Annotation => Part::AnnotationMark { open: byte == b'{' },
            _ => Part::Bracket(byte),
        }
    }
}

impl Token {
    fn term(self) -> bool {
        matches!(
            self,
            Self::Name { .. }
                | Self::Iri(_)
                | Self::String(_)
                | Self::Group(
                    Group::Properties | Group::Collection | Group::Expression | Group::Triple
                )
                | Self::Leaf(
                    Part::Boolean
                        | Part::Number
                        | Part::TypePredicate
                        | Part::Anonymous
                        | Part::BlankNode
                        | Part::Variable,
                    _
                )
        )
    }
}

const MAX_DEPTH: u8 = 32;

impl<'s, S: Sink<Part>> Scanner<'s, '_, S> {
    fn rest(&self) -> &'s str {
        &self.source[self.at..]
    }

    fn emit(&mut self, part: Part, len: usize) {
        self.sink.token(part, self.at..self.at + len);
        self.at += len;
    }

    fn trivia(&mut self) -> bool {
        loop {
            self.at = lex::whitespace(self.source.as_bytes(), self.at);
            let bytes = self.rest().as_bytes();
            if bytes.first() != Some(&b'#') {
                return !bytes.is_empty();
            }
            self.emit(Part::Comment, ascii::line_end(bytes));
        }
    }

    // Include comments before commas in the object list. Peek only across
    // trivia so comments outside the list stay in the enclosing scope.
    fn following(&self) -> &'s str {
        let bytes = self.source.as_bytes();
        let mut at = lex::whitespace(bytes, self.at);
        while bytes.get(at) == Some(&b'#') {
            at += ascii::line_end(&bytes[at..]);
            at = lex::whitespace(bytes, at);
        }
        &self.source[at..]
    }

    fn sequence(&mut self, group: Group, depth: u8) {
        use Position::*;
        let first = match (self.rdf, group) {
            (Rdf::Sparql, _) | (_, Group::Collection) => Flat,
            (_, Group::Properties | Group::Annotation) => Predicate,
            _ => Subject,
        };
        let mut position = first;
        let mut after_value = false;
        let mut expression = false;
        let close = group.closer();
        while self.trivia() {
            if group != Group::Document && self.rest().as_bytes().starts_with(close) {
                self.emit(group.mark(close[0]), close.len());
                break;
            }
            let mut token = lex::next(self.rdf, self.rest(), after_value);
            // A compact expression such as FILTER(?n<3&&?m>1) must not
            // turn its comparisons into an IRI. In an RDF collection,
            // consecutive IRIs like (<a> <b>) are perfectly normal.
            if self.rdf == Rdf::Sparql {
                if matches!(token, Token::Group(Group::Collection))
                    && (expression || matches!(group, Group::Document | Group::Expression))
                {
                    token = Token::Group(Group::Expression);
                }
                after_value = group == Group::Expression && token.term();
                expression = matches!(token, Token::Leaf(Part::Keyword | Part::Function, _));
            }
            match token {
                Token::Leaf(Part::Directive, len) if self.rdf == Rdf::Turtle => {
                    self.directive(len);
                    position = first;
                }
                Token::Leaf(Part::Delimiter(mark), len) => {
                    if mark == b'.' {
                        position = first;
                    } else if mark == b';' && first != Flat {
                        position = Predicate;
                    }
                    self.emit(Part::Delimiter(mark), len);
                }
                _ if position == Flat || !token.term() => self.consume(token, depth),
                _ if position == Subject => {
                    if matches!(token, Token::Group(Group::Properties)) {
                        self.consume(token, depth);
                    } else {
                        self.sink.open(Part::Subject, self.at);
                        self.consume(token, depth);
                        self.sink.close(self.at);
                    }
                    position = Predicate;
                }
                _ if position == Predicate => {
                    self.sink.open(Part::Predicate, self.at);
                    self.consume(token, depth);
                    self.sink.close(self.at);
                    position = Object;
                }
                _ => self.objects(token, depth),
            }
        }
    }

    fn objects(&mut self, first: Token, depth: u8) {
        self.sink.open(Part::Objects, self.at);
        self.consume(first, depth);
        while self.following().starts_with(',') {
            self.trivia();
            self.emit(Part::Delimiter(b','), 1);
            if !self.trivia() {
                break;
            }
            let object = lex::next(self.rdf, self.rest(), false);
            if !object.term() {
                break;
            }
            self.consume(object, depth);
        }
        self.sink.close(self.at);
    }

    fn consume(&mut self, token: Token, depth: u8) {
        match token {
            Token::Name { colon, len } => self.name(colon, len, false),
            Token::Iri(len) => self.iri(len, false),
            Token::String(quote) => self.string(quote),
            Token::Leaf(part, len) => self.emit(part, len),
            Token::Unknown(len) => self.at += len,
            Token::Group(group) => {
                let region = match group {
                    Group::Triple => Some(Part::Triple),
                    Group::Annotation => Some(Part::Annotation),
                    _ => None,
                };
                if let Some(part) = region {
                    self.sink.open(part, self.at);
                }
                self.emit(group.mark(self.rest().as_bytes()[0]), group.closer().len());
                if depth < MAX_DEPTH {
                    self.sequence(group, depth + 1);
                }
                if region.is_some() {
                    self.sink.close(self.at);
                }
            }
        }
    }

    fn directive(&mut self, len: usize) {
        let word = &self.rest()[..len];
        let dotted = word.starts_with('@');
        let prefix = word.trim_start_matches('@').eq_ignore_ascii_case("prefix");
        self.sink.open(Part::Declaration, self.at);
        self.emit(Part::Directive, len);
        if prefix
            && self.trivia()
            && let Token::Name { colon, .. } = lex::next(self.rdf, self.rest(), false)
        {
            self.namespace(colon, false);
        }
        if self.trivia()
            && let Token::Iri(len) = lex::next(self.rdf, self.rest(), false)
        {
            self.iri(len, false);
            if dotted && self.following().starts_with('.') {
                self.trivia();
                self.emit(Part::Delimiter(b'.'), 1);
            }
        }
        self.sink.close(self.at);
    }

    fn namespace(&mut self, colon: usize, typed: bool) {
        self.sink
            .token(Part::Namespace { typed }, self.at..self.at + colon + 1);
        if colon != 0 {
            self.emit(Part::Prefix, colon);
        }
        self.at += 1;
    }

    fn name(&mut self, colon: usize, len: usize, typed: bool) {
        let range = self.at..self.at + len;
        if self.rdf == Rdf::Turtle {
            self.sink.token(Part::Prefixed, range.clone());
        }
        if typed {
            self.sink.token(Part::Datatype, range);
        }
        self.namespace(colon, typed);
        if len > colon + 1 {
            self.emit(Part::Local, len - colon - 1);
        }
    }

    fn iri(&mut self, len: usize, typed: bool) {
        let start = self.at;
        self.emit(Part::Iri { typed }, len);
        if typed {
            self.sink.token(Part::Datatype, start..self.at);
        }
        if self.rdf == Rdf::Sparql {
            self.sink.token(Part::Angle, start..start + 1);
            if self.source.as_bytes()[self.at - 1] == b'>' {
                self.sink.token(Part::Angle, self.at - 1..self.at);
            }
        }
    }

    fn string(&mut self, quote: u8) {
        const DOUBLE: AsciiByteSet = AsciiByteSet::new(b"\"\\\r\n");
        const SINGLE: AsciiByteSet = AsciiByteSet::new(b"'\\\r\n");
        let start = self.at;
        let long = self.rest().as_bytes().starts_with(&[quote; 3]);
        let width = if long { 3 } else { 1 };
        let stops = if quote == b'"' { &DOUBLE } else { &SINGLE };
        self.at += width;
        let mut escape = None;
        let closed = loop {
            let rest = self.rest().as_bytes();
            let next = if long {
                memchr2(quote, b'\\', rest)
            } else {
                stops.find(rest)
            };
            let Some(delta) = next else {
                self.at = self.source.len();
                break false;
            };
            self.at += delta;
            let bytes = &rest[delta..];
            if matches!(bytes[0], b'\r' | b'\n') {
                break false;
            }
            if bytes[0] == b'\\' {
                escape.get_or_insert(self.at);
                self.at += escape_len(self.rest());
            } else if long && !bytes.starts_with(&[quote; 3]) {
                self.at += 1;
            } else {
                self.at += width;
                break true;
            }
        };
        self.sink
            .token(Part::String { quote, long }, start..self.at);
        let tail = if closed { self.following() } else { "" };
        // The Turtle query captures both the string and the typed value.
        // Emit both parents before any escapes in the string.
        if self.rdf == Rdf::Turtle && tail.starts_with("^^") {
            self.sink.token(Part::TypedValue, start..self.at);
        }
        while let Some(at) = escape {
            let end = at + escape_len(&self.source[at..self.at]);
            self.sink.token(Part::Escape, at..end);
            escape = memchr(b'\\', &self.source.as_bytes()[end..self.at]).map(|delta| end + delta);
        }
        if tail.starts_with('@') && tail.as_bytes().get(1).is_some_and(u8::is_ascii_alphabetic) {
            self.trivia();
            self.emit(Part::Language, lex::lang_end(tail.as_bytes()));
        } else if tail.starts_with("^^") {
            self.trivia();
            self.emit(Part::DatatypeMarker, 2);
            if self.trivia() {
                match lex::next(self.rdf, self.rest(), false) {
                    Token::Name { colon, len } => self.name(colon, len, true),
                    Token::Iri(len) => self.iri(len, true),
                    _ => {}
                }
            }
        }
    }
}

fn escape_len(text: &str) -> usize {
    let bytes = text.as_bytes();
    if matches!(bytes.get(1), Some(b'\r' | b'\n')) {
        1
    } else {
        lex::unicode_escape(bytes).unwrap_or_else(|| ascii::next_char(text, 1))
    }
}
