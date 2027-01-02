//! Only lexical roles of declarations are needed. An entity reference is
//! always a token and never an instruction to read or substitute content.

use swc_next_simd::memchr::AsciiByteSet;

use super::{Literal, Part, Scanner, Sink, name_end, token_end};

impl<'s, S: Sink<Part<'s>>> Scanner<'s, '_, S> {
    pub(super) fn doctype(&mut self) {
        self.sink.open_scope(Part::Doctype, self.at);
        self.take(Part::TagBegin, 2);
        self.take(Part::DoctypeKeyword, b"DOCTYPE".len());
        self.spaces();
        self.emit(Part::Root, name_end(self.source, self.at));
        self.external_id("DOCTYPE");
        self.spaces();
        if self.byte() == Some(b'[') {
            self.subset();
            self.spaces();
        }
        if self.byte() == Some(b'>') {
            self.take(Part::TagEnd, 1);
        }
        self.sink.close_scope(self.at);
    }

    fn subset(&mut self) {
        self.sink.open_scope(Part::Subset, self.at);
        self.take(Part::SubsetMark, 1);
        loop {
            self.spaces();
            match self.byte() {
                None => break,
                Some(b']') => {
                    self.take(Part::SubsetMark, 1);
                    break;
                }
                Some(b'%') => self.reference(false),
                Some(b'<') if self.starts(b"<!--") => self.comment(),
                Some(b'<') if self.starts(b"<?") => self.instruction(),
                Some(b'<') if self.starts(b"<!") => self.declaration(),
                Some(b'<') => break,
                _ => self.recover(),
            }
        }
        self.sink.close_scope(self.at);
    }

    fn declaration(&mut self) {
        let start = self.at + 2;
        let end = name_end(self.source, start);
        let kind = &self.source[start..end];
        let (mark, keyword, name) = match kind {
            "ENTITY" => (Part::DeclarationMark, Part::EntityKeyword, Part::EntityName),
            "ELEMENT" | "ATTLIST" => (Part::Delimiter, Part::Keyword, Part::Element),
            "NOTATION" => (Part::Delimiter, Part::Keyword, Part::Constant),
            _ => {
                self.emit(Part::Error, end);
                return;
            }
        };
        self.emit(mark, start);
        self.emit(keyword, end);
        self.spaces();
        if kind == "ENTITY" && self.byte() == Some(b'%') {
            let start = self.at;
            self.at += 1;
            self.spaces();
            self.sink.token(Part::ParameterMark, start..self.at);
            self.sink.token(Part::Operator, start..start + 1);
        }
        self.emit(name, name_end(self.source, self.at));
        match kind {
            "ELEMENT" | "ATTLIST" => self.content_model(kind == "ATTLIST"),
            _ => {
                self.external_id(kind);
                self.spaces();
                if kind == "ENTITY" && matches!(self.byte(), Some(b'\'' | b'"')) {
                    self.literal(Literal::Entity, self.bytes.len());
                } else if self.starts(b"NDATA") {
                    self.take(Part::Keyword, 5);
                    self.spaces();
                    self.emit(Part::Label, name_end(self.source, self.at));
                }
            }
        }
        self.spaces();
        if self.byte() == Some(b'>') {
            self.take(mark, 1);
        }
    }

    fn external_id(&mut self, context: &str) {
        let before = self.at;
        self.spaces();
        let start = self.at;
        let end = name_end(self.source, start);
        let keyword = &self.source[start..end];
        if !matches!(keyword, "PUBLIC" | "SYSTEM") {
            return;
        }
        self.at = end;
        self.spaces();
        if context == "ENTITY" {
            self.sink.token(Part::EntityType, before..self.at);
        }
        let part = if context == "DOCTYPE" {
            Part::DocumentIdKeyword
        } else {
            Part::Keyword
        };
        self.sink.token(part, start..end);
        if keyword == "PUBLIC" && matches!(self.byte(), Some(b'\'' | b'"')) {
            let kind = if context == "ENTITY" {
                Literal::Public
            } else {
                Literal::DocumentPublic
            };
            self.literal(kind, self.bytes.len());
            self.spaces();
        }
        if matches!(self.byte(), Some(b'\'' | b'"')) {
            let kind = match context {
                "DOCTYPE" => Literal::DocumentUri,
                "NOTATION" => Literal::NotationUri,
                _ => Literal::System,
            };
            self.literal(kind, self.bytes.len());
        }
    }

    fn content_model(&mut self, attributes: bool) {
        let mut attribute_name = attributes;
        let mut grouped = false;
        loop {
            if S::SCOPES {
                // TextMate only scopes references inside content models.
                // Quoted defaults still determine where delimiters are literal.
                const SPECIAL: AsciiByteSet = AsciiByteSet::new(b"<>]%'\"");
                let rest = &self.bytes[self.at..];
                self.at += SPECIAL.find(rest).unwrap_or(rest.len());
            } else {
                self.spaces();
            }
            match self.byte() {
                None | Some(b'<' | b'>' | b']') => break,
                Some(b'(' | b')') => {
                    grouped = self.bytes[self.at] == b'(';
                    self.take(Part::Bracket, 1);
                }
                Some(b'|' | b',' | b'?' | b'*' | b'+') => self.take(Part::Operator, 1),
                Some(b'%') => self.reference(false),
                Some(b'\'' | b'"') => {
                    self.literal(Literal::Default, self.bytes.len());
                    attribute_name = attributes;
                }
                Some(ch) => {
                    let end = token_end(self.source, self.at + usize::from(ch == b'#'));
                    if end == self.at {
                        self.recover();
                        continue;
                    }
                    let part = match &self.source[self.at..end] {
                        _ if attributes && grouped => Part::String,
                        "#REQUIRED" | "#IMPLIED" | "#FIXED" => {
                            attribute_name = attributes;
                            Part::Modifier
                        }
                        _ if attribute_name => {
                            attribute_name = false;
                            Part::Property
                        }
                        "ANY" | "EMPTY" if !attributes && !grouped => Part::Symbol,
                        "#PCDATA" => Part::Type,
                        "CDATA" | "ID" | "IDREF" | "IDREFS" | "ENTITY" | "ENTITIES" | "NMTOKEN"
                        | "NMTOKENS" | "NOTATION"
                            if attributes =>
                        {
                            Part::Type
                        }
                        _ => Part::Property,
                    };
                    self.emit(part, end);
                }
            }
        }
    }
}
