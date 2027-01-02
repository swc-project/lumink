use memchr::{memchr, memchr2, memmem};

use super::{Literal, Part, Scanner, Sink, XmlFamily, name_end};

impl<'s, S: Sink<Part<'s>>> Scanner<'s, '_, S> {
    pub(super) fn instruction(&mut self) {
        let start = self.at + 2;
        let end = memmem::find(&self.bytes[start..], b"?>")
            .map_or(self.bytes.len(), |offset| start + offset);
        let target_end = name_end(self.source, start);
        let target = &self.source[start..target_end];
        let generic = !matches!(target, "xml" | "xml-model" | "xml-stylesheet");
        let html_attrs = S::SCOPES && self.lang == XmlFamily::Xhtml && !generic;
        self.sink.open(Part::Instruction(generic), self.at);
        self.emit(Part::InstructionMark, start);
        self.emit(Part::Target, target_end);
        while self.at < end {
            let space = self.at;
            self.spaces();
            if self.at == end {
                break;
            }
            if matches!(self.byte(), Some(b'\'' | b'"')) {
                self.literal(Literal::Instruction, end);
                continue;
            }
            let start = self.at;
            let name_end = name_end(self.source, start);
            if name_end == start {
                self.at = crate::ascii::next_char(self.source, start);
                continue;
            }
            let name = &self.source[start..name_end];
            if html_attrs {
                self.sink.open(Part::Attribute(name), start);
            } else if S::SCOPES && space < start {
                let lead = usize::from(self.bytes[start - 1] == b' ');
                self.sink
                    .token(Part::PseudoAttribute, start - lead..name_end);
            }
            if !generic {
                self.sink.token(Part::PseudoName, start..name_end);
            }
            self.at = name_end;
            self.spaces();
            if self.byte() == Some(b'=') {
                if !generic {
                    self.sink.token(Part::PseudoEquals, self.at..self.at + 1);
                }
                self.at += 1;
                self.spaces();
                if matches!(self.byte(), Some(b'\'' | b'"')) {
                    let kind = match (target, name) {
                        ("xml", "version") => Literal::Version,
                        ("xml", "encoding") => Literal::Encoding,
                        ("xml", "standalone") => Literal::Standalone,
                        _ if generic => Literal::Instruction,
                        _ => Literal::Pseudo,
                    };
                    self.literal(kind, end);
                }
            }
            if html_attrs {
                self.sink.close(self.at);
            }
        }
        if self.at < self.bytes.len() {
            self.take(Part::InstructionMark, 2);
        }
        self.sink.close(self.at);
    }

    // XML has no backslash-escaped quotes. Each literal class determines
    // which references are recognized and whether '<' ends recovery early.
    pub(super) fn literal(&mut self, kind: Literal, limit: usize) -> &'s str {
        let quote = self.bytes[self.at];
        self.sink.open(Part::Quoted(kind, quote), self.at);
        self.take(Part::Quote(kind, false), 1);
        let start = self.at;
        let rest = &self.bytes[start..limit];
        let end = match kind {
            Literal::Attribute | Literal::Pseudo | Literal::Default => memchr2(quote, b'<', rest),
            _ => memchr(quote, rest),
        }
        .map_or(limit, |offset| start + offset);
        if kind == Literal::NotationUri {
            self.sink.token(Part::SpecialString, start..end);
        }
        self.sink.token(Part::Value(kind), start..end);
        while self.at < end {
            let bytes = &self.bytes[self.at..end];
            let next = match kind {
                Literal::Attribute | Literal::Pseudo | Literal::Default => memchr(b'&', bytes),
                Literal::Entity => memchr2(b'&', b'%', bytes),
                _ => None,
            };
            let Some(offset) = next else {
                break;
            };
            self.at += offset;
            self.reference(true);
        }
        self.at = end;
        if self.at < limit && self.bytes[self.at] == quote {
            self.take(Part::Quote(kind, true), 1);
        }
        self.sink.close(self.at);
        &self.source[start..end]
    }

    pub(super) fn reference(&mut self, in_attribute: bool) {
        let parameter = self.bytes[self.at] == b'%';
        let start = self.at + 1;
        let end = if !parameter && self.bytes.get(start) == Some(&b'#') {
            let hex = self.bytes.get(start + 1) == Some(&b'x');
            let digits = start + 1 + usize::from(hex);
            let mut pos = digits;
            while self
                .bytes
                .get(pos)
                .is_some_and(|b| b.is_ascii_digit() || hex && b.is_ascii_hexdigit())
            {
                pos += 1;
            }
            if pos == digits { start } else { pos }
        } else {
            name_end(self.source, start)
        };
        if end == start || self.bytes.get(end) != Some(&b';') {
            self.take(
                if parameter {
                    Part::Error
                } else {
                    Part::BadReference
                },
                1,
            );
            return;
        }
        let name = &self.source[start..end];
        let role = if parameter {
            Part::ParameterReference
        } else {
            Part::Reference(name, in_attribute)
        };
        self.sink.token(role, self.at..end + 1);
        if !parameter && matches!(name, "amp" | "lt" | "gt" | "quot" | "apos") {
            self.sink.token(Part::Predefined, self.at..end + 1);
        }
        self.sink.token(Part::ReferenceMark, self.at..start);
        if self.lang != XmlFamily::Xhtml || !name.starts_with('#') {
            self.sink.token(Part::ReferenceMark, end..end + 1);
        }
        self.at = end + 1;
    }
}
