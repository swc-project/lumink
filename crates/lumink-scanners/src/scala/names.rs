//! The previous significant role and one name of lookahead disambiguate
//! contextual keywords, parameter clauses and symbolic method calls.

use memchr::memchr3;

use super::{Declaration as D, Part, Path, Rename, Scanner, Sink, scan::Group};
use crate::{ascii, code};

#[derive(Clone, Copy)]
pub(super) enum Position {
    Start,
    Value,
    Member,
    Name(D),
    Header(D),
    Type,
    Qualified,
    Access,
    ParameterColon,
    Pattern,
    EnumStart,
    EnumCases,
}

#[derive(Clone, Copy, PartialEq)]
enum Selector {
    Plain,
    AfterArrow,
    AfterAs,
}

impl<S: Sink<Part>> Scanner<'_, S> {
    pub(super) fn starts_name(&self, at: usize) -> bool {
        match self.bytes.get(at) {
            Some(b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'$' | b'`') => true,
            Some(128..) => self.source[at..]
                .chars()
                .next()
                .is_some_and(unicode_ident::is_xid_start),
            _ => false,
        }
    }

    pub(super) fn name_end(&self, at: usize) -> usize {
        if self.bytes[at] == b'`' {
            let rest = &self.bytes[at + 1..];
            return memchr3(b'`', b'\r', b'\n', rest).map_or(self.bytes.len(), |n| {
                at + 1 + n + usize::from(rest[n] == b'`')
            });
        }
        let mut end = code::ident_end(self.source, at, b"$");
        // A name ending in '_' can continue with an operator suffix (e.g. x_=).
        if self.bytes[end - 1] == b'_' && end > at + 1 {
            end = self.operator_end(end);
        }
        end
    }

    pub(super) fn word(&mut self, group: Group, position: Position, depth: u8) -> Position {
        use Position::*;
        let at = self.cursor;
        let end = self.name_end(at);
        let word = &self.source[at..end];
        let next = end + ascii::skip_spaces(&self.bytes[end..]);
        let follows = self.bytes.get(next).copied();
        let upper = word.as_bytes()[0].is_ascii_uppercase();
        if self.bytes.get(end) == Some(&b'"') && self.bytes[at] != b'`' {
            self.string(end, depth);
            return Value;
        }
        if let Name(declaration) = position {
            let name = match declaration {
                D::Given if upper => Part::Type,
                D::Val | D::Var if group == Group::ClassParameters => Part::Field(declaration),
                _ => Part::Name(declaration),
            };
            self.consume(name, end);
            if matches!(declaration, D::Function) {
                self.sink.token(Part::Function, at..end);
            }
            if matches!(declaration, D::Alias) || (upper && !matches!(declaration, D::Given)) {
                self.sink.token(Part::TypeName, at..end);
            }
            return Header(declaration);
        }
        if matches!(position, Member) {
            if matches!(follows, Some(b'(' | b'{')) {
                self.sink.token(Part::Method, at..end);
            }
            self.consume(Part::Property, end);
            if upper {
                self.sink.token(Part::Type, at..end);
            } else if matches!(word, "isInstanceOf" | "asInstanceOf") {
                self.sink.token(Part::TypeOf, at..end);
            }
            return Value;
        }
        if matches!(word, "package" | "import" | "export") && self.starts_name(next) {
            let path = match word {
                "package" => Path::Package,
                "import" => Path::Import,
                _ => Path::Export,
            };
            if word == "package" && self.next_word(next) == "object" {
                self.consume(Part::PathKeyword(path), end);
                self.cursor = next;
                self.consume(Part::Declaration(D::PackageObject), next + "object".len());
                return Name(D::PackageObject);
            }
            self.path(path, end);
            return Start;
        }
        if word == "end" && matches!(position, Start | EnumStart) && self.starts_name(next) {
            let marker_end = self.name_end(next);
            let name = &self.source[next..marker_end];
            if matches!(name, "if" | "match" | "for" | "while") {
                self.consume(Part::EndFlow, marker_end);
            } else {
                self.sink.token(Part::EndMarker, at..marker_end);
                self.consume(Part::End, end);
                self.sink.token(
                    Part::EndName(name.as_bytes()[0].is_ascii_uppercase()),
                    next..marker_end,
                );
                self.cursor = marker_end;
            }
            return Start;
        }
        if let Some((part, after)) = self.keyword(group, position, end, next) {
            self.consume(part, end);
            return after;
        }

        let (part, after) = match position {
            _ if matches!(
                group,
                Group::ClassParameters | Group::Parameters | Group::Parens
            ) && follows == Some(b':')
                && self.operator_end(next) == next + 1 =>
            {
                let role = if group == Group::ClassParameters {
                    Part::ClassParameter
                } else {
                    Part::Parameter
                };
                (role, ParameterColon)
            }
            Type if follows == Some(b'.') => {
                if upper {
                    self.sink.token(Part::Type, at..end);
                }
                self.cursor = end;
                return Qualified;
            }
            _ if matches!(position, Type) || group == Group::Types => {
                (if upper { Part::Type } else { Part::TypeName }, Value)
            }
            EnumCases => {
                if upper {
                    self.sink.token(Part::Type, at..end);
                }
                (Part::TypeName, EnumCases)
            }
            Pattern => {
                if upper {
                    self.sink.token(Part::Type, at..end);
                }
                self.cursor = end;
                return Value;
            }
            Value
                if self.starts_name(next)
                    || matches!(follows, Some(b'0'..=b'9' | b'"' | b'{' | b'(')) =>
            {
                (Part::Infix, Start)
            }
            _ => {
                if matches!(follows, Some(b'(' | b'[' | b'{')) {
                    self.sink.token(Part::Function, at..end);
                    if upper && follows != Some(b'[') {
                        self.sink.token(Part::Constructor, at..end);
                    }
                }
                if upper {
                    if follows == Some(b'.') {
                        self.sink.token(Part::TypeName, at..end);
                    }
                    self.sink.token(Part::Type, at..end);
                } else if word == "classOf" {
                    self.sink.token(Part::TypeOf, at..end);
                }
                self.cursor = end;
                return Value;
            }
        };
        self.consume(part, end);
        after
    }

    fn next_word(&self, at: usize) -> &str {
        &self.source[at..at + ascii::word_len(&self.bytes[at..])]
    }

    fn keyword(
        &mut self,
        group: Group,
        position: Position,
        end: usize,
        next: usize,
    ) -> Option<(Part, Position)> {
        use Position::*;
        let at = self.cursor;
        let word = &self.source[at..end];
        let follows = self.bytes.get(next).copied();
        Some(match word {
            "def" => (Part::Declaration(D::Function), Name(D::Function)),
            "class" | "object" | "trait" => (Part::Declaration(D::Class), Name(D::Class)),
            "enum" if self.starts_name(next) => (Part::Declaration(D::Enum), Name(D::Enum)),
            "type" => (Part::Declaration(D::Alias), Name(D::Alias)),
            "given" if self.starts_name(next) || follows == Some(b'[') => {
                (Part::Declaration(D::Given), Name(D::Given))
            }
            "val" => (Part::Declaration(D::Val), Name(D::Val)),
            "var" => (Part::Declaration(D::Var), Name(D::Var)),
            "extension" if matches!(follows, Some(b'[' | b'(')) => {
                (Part::DeclarationWord, Header(D::Function))
            }
            "using"
                if matches!(
                    group,
                    Group::Parens | Group::Parameters | Group::ClassParameters
                ) && matches!(position, Start)
                    && self.starts_name(next) =>
            {
                (Part::DeclarationWord, Start)
            }
            "new" => (Part::New, Type),
            "extends" | "with" | "derives" => (Part::DeclarationWord, Type),
            "case" if matches!(self.next_word(next), "class" | "object") => {
                (Part::DeclarationWord, Start)
            }
            "case" if matches!(position, EnumStart) => (Part::Control, EnumCases),
            "case" => {
                // Comma-separated enum cases have no pattern arrow. Only
                // inspect the next name so a malformed line stays linear.
                let name_end = next + self.next_word(next).len();
                let tail = name_end + ascii::skip_spaces(&self.bytes[name_end..]);
                if follows.is_some_and(|b| b.is_ascii_uppercase())
                    && matches!(
                        self.bytes.get(tail),
                        None | Some(b',' | b'\r' | b'\n' | b'}' | b';')
                    )
                {
                    (Part::Control, EnumCases)
                } else {
                    self.sink.token(Part::CaseArm, at..end);
                    (Part::Control, Pattern)
                }
            }
            "override" | "implicit" => (Part::DeclarationModifier, Start),
            "lazy" | "final" | "sealed" | "abstract" => (Part::Modifier, Start),
            "protected" | "private" => (Part::Access, Access),
            "inline" | "transparent" | "opaque" | "infix" | "open" | "erased" | "into"
                if is_modifier_target(self.next_word(next)) =>
            {
                (
                    if word == "inline" {
                        Part::Inline
                    } else {
                        Part::Modifier
                    },
                    Start,
                )
            }
            "return" => (Part::Return, Start),
            "throw" => (Part::Throw, Start),
            "try" | "catch" | "finally" => (Part::Exception, Start),
            "for" | "while" | "do" | "yield" | "forSome" | "if" | "then" | "else" | "match" => {
                (Part::Control, Start)
            }
            "this" => (Part::This, Value),
            "super" => (Part::Super, Value),
            "true" | "false" => (Part::Boolean, Value),
            "null" => (Part::Null, Value),
            "_" => (Part::Wildcard, Value),
            _ => return None,
        })
    }

    fn path(&mut self, path: Path, end: usize) {
        self.sink.open(Part::Path(path), self.cursor);
        self.consume(Part::PathKeyword(path), end);
        let mut selector = None;
        while let Some(&byte) = self.bytes.get(self.cursor) {
            let at = self.cursor;
            match byte {
                b'\r' | b'\n' if selector.is_none() => break,
                b';' => {
                    self.cursor += 1;
                    break;
                }
                b'/' if matches!(self.bytes.get(at + 1), Some(b'/' | b'*')) => self.comment(),
                b'.' => self.consume(Part::PathDot(path), at + 1),
                b',' => {
                    if selector.is_some() {
                        selector = Some(Selector::Plain);
                    }
                    self.consume(Part::Delimiter, at + 1);
                }
                b'{' if selector.is_none() && !matches!(path, Path::Package) => {
                    selector = Some(Selector::Plain);
                    self.sink.open(Part::Selector(path), at);
                    self.consume(Part::Bracket, at + 1);
                }
                b'}' if selector.is_some() => {
                    selector = None;
                    self.consume(Part::Bracket, at + 1);
                    self.sink.close(self.cursor);
                }
                b'{' | b'}' | b':' => break,
                b'=' if selector.is_some() && self.bytes.get(at + 1) == Some(&b'>') => {
                    selector = Some(Selector::AfterArrow);
                    self.consume(Part::RenameArrow, at + 2);
                }
                _ if self.starts_name(at) || byte == b'*' => {
                    let end = if byte == b'*' {
                        at + 1
                    } else {
                        self.name_end(at)
                    };
                    let name = &self.source[at..end];
                    if name == "given" && matches!(path, Path::Import) {
                        self.consume(Part::ImportGiven, end);
                        continue;
                    }
                    let upper = byte.is_ascii_uppercase();
                    let next = end + ascii::skip_spaces(&self.bytes[end..]);
                    let tail = &self.bytes[next..];
                    let renamed = selector.is_some() && tail.starts_with(b"=>");
                    let role = match (renamed, selector) {
                        (true, _) => Part::Renamed(path, Rename::From, upper),
                        (_, Some(Selector::AfterArrow)) => Part::Renamed(path, Rename::To, upper),
                        _ => Part::PathName(path, upper),
                    };
                    self.consume(role, end);
                    if selector.is_none()
                        && !matches!(path, Path::Package)
                        && !matches!(name, "_" | "*")
                    {
                        if upper && matches!(path, Path::Import) {
                            self.sink.token(Part::TypeName, at..end);
                        }
                        self.sink.token(Part::Namespace, at..end);
                    }
                    if upper {
                        self.sink.token(Part::TypeName, at..end);
                        if (selector.is_none() && matches!(path, Path::Export))
                            || (selector == Some(Selector::Plain)
                                && !renamed
                                && self.next_word(next) != "as")
                        {
                            self.sink.token(Part::TypeName, at..end);
                        }
                    }
                    if selector.is_some() && name == "as" {
                        selector = Some(Selector::AfterAs);
                    }
                }
                _ => self.cursor = ascii::next_char(self.source, at),
            }
        }
        if selector.is_some() {
            self.sink.close(self.cursor);
        }
        self.sink.close(self.cursor);
    }
}

fn is_modifier_target(word: &str) -> bool {
    matches!(
        word,
        "def"
            | "class"
            | "object"
            | "trait"
            | "enum"
            | "val"
            | "var"
            | "type"
            | "given"
            | "inline"
            | "final"
            | "transparent"
            | "open"
            | "implicit"
            | "override"
    )
}
