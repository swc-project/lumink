use super::scan::{is_constant, keyword};
use super::{Part, Region, Role as R, Scanner, Sink};
use crate::ascii;

struct Header {
    kind: R,
    ty: usize,
    ty_end: usize,
    name: usize,
    name_end: usize,
}

impl<S: Sink<Part>> Scanner<'_, S> {
    pub(super) fn path(&mut self, import: bool, end: usize) {
        self.open(if import { R::Import } else { R::Package });
        let mut path = self.spaces(end);
        if import && self.bytes[path..].starts_with(b"static") && self.spaces(path + 6) > path + 6 {
            self.token(R::StaticImport, self.at, path + 6);
            self.take(R::Keyword, end);
            self.token(R::Keyword, path, path + 6);
            path = self.spaces(path + 6);
        } else {
            self.take(
                if import {
                    R::ImportWord
                } else {
                    R::PackageWord
                },
                end,
            );
        }
        self.at = path;
        self.open(if import {
            R::ImportPath
        } else {
            R::PackagePath
        });
        while self.ident_start(self.at) {
            self.take(R::Identifier, self.word_end(self.at));
            if self.byte() != Some(b'.') {
                break;
            }
            self.take(if import { R::PathDot } else { R::Dot }, self.at + 1);
            if self.byte() == Some(b'*') {
                self.at += 1;
                break;
            }
        }
        self.close();
        self.consume(b';', R::Terminator);
        self.close();
    }

    /// Inspect the short declaration prefix before choosing a parent scope.
    /// Avoid unbounded speculative scans for malformed generics and modifiers.
    fn header(&self, first_end: usize) -> Option<Header> {
        let mut ty = self.at;
        let mut end = first_end;
        for _ in 0..8 {
            let word = &self.source[ty..end];
            let role = keyword(word);
            let next = self.spaces(end);
            if matches!(role, Some(R::Access | R::Static | R::Final | R::Modifier)) {
                if !self.ident_start(next) {
                    return None;
                }
                ty = next;
                end = self.word_end(ty);
                continue;
            }

            let class = role == Some(R::ClassWord) || matches!(word, "trait" | "record");
            let typed = class
                || matches!(role, Some(R::Primitive | R::Def))
                || self.bytes[ty].is_ascii_uppercase();
            let (ty_end, name, name_end) = if ty != self.at
                && !self.ident_start(next)
                && self.bytes.get(end) != Some(&b'<')
                && self.bytes.get(end) != Some(&b'[')
            {
                (ty, ty, end)
            } else if typed {
                let ty_end = self.type_end(end);
                let name = self.spaces(ty_end);
                if name == ty_end || !self.ident_start(name) {
                    return None;
                }
                (ty_end, name, self.word_end(name))
            } else {
                return None;
            };

            let kind = if class {
                R::Class
            } else {
                let after = self.spaces(name_end);
                match self.bytes.get(after) {
                    Some(b'(') => R::Method,
                    Some(b'=') if !matches!(self.bytes.get(after + 1), Some(b'=' | b'~')) => {
                        R::Definition
                    }
                    None | Some(b'\r' | b'\n' | b';' | b'}') => R::Definition,
                    _ => return None,
                }
            };
            return Some(Header {
                kind,
                ty,
                ty_end,
                name,
                name_end,
            });
        }
        None
    }

    fn type_end(&self, mut end: usize) -> usize {
        if self.bytes.get(end) == Some(&b'<') {
            let mut depth = 0;
            for (offset, &byte) in self.bytes[end..].iter().take(256).enumerate() {
                match byte {
                    b'<' => depth += 1,
                    b'>' => {
                        depth -= 1;
                        if depth == 0 {
                            end += offset + 1;
                            break;
                        }
                    }
                    b'\r' | b'\n' | b';' | b'=' | b'(' | b'{' | b'}' => break,
                    _ => {}
                }
            }
        }
        while self.bytes[end..].starts_with(b"[]") {
            end += 2;
        }
        end
    }

    pub(super) fn declaration(&mut self, region: Region, first_end: usize) -> bool {
        let Some(header) = self.header(first_end) else {
            return false;
        };
        let Header {
            kind,
            ty,
            ty_end,
            name,
            name_end,
        } = header;
        let scoped = kind != R::Definition || region != Region::Block;
        if scoped {
            self.open(kind);
        }
        if kind == R::Method {
            self.token(R::ReturnType, self.at, name);
        }
        while self.at < ty {
            let end = self.word_end(self.at);
            let modifier = keyword(&self.source[self.at..end]).unwrap();
            self.take(modifier, end);
            self.at = self.spaces(end);
        }
        if kind == R::Class {
            self.token(R::ClassIdentifier, ty, name_end);
            self.take(R::ClassWord, ty_end);
        } else if ty < ty_end {
            self.ty(ty_end);
        }
        self.at = name;
        match kind {
            R::Class => {
                self.name(R::ClassName, name_end);
                self.class_parents();
                self.body(Region::Class, R::ClassBody, R::ClassEnd);
            }
            R::Method => {
                self.open(R::Signature);
                self.name(R::MethodName, name_end);
                self.at = self.spaces(self.at);
                self.take(R::Bracket, self.at + 1);
                self.parameters(false);
                self.consume(b')', R::Bracket);
                self.close();
                self.body(Region::Block, R::MethodBody, R::Brace);
            }
            _ => {
                let constant = is_constant(&self.source[name..name_end]);
                if scoped {
                    self.name(
                        if constant {
                            R::DefinedConstant
                        } else {
                            R::DefinedName
                        },
                        name_end,
                    );
                } else {
                    self.take(R::Identifier, name_end);
                    if constant {
                        self.token(R::Constant, name, name_end);
                    }
                }
                self.at = self.spaces(self.at);
                if self.byte() == Some(b'=') {
                    self.take(R::Assignment, self.at + 1);
                    self.region(Region::Initializer);
                }
            }
        }
        if scoped {
            self.close();
        }
        true
    }

    fn ty(&mut self, end: usize) {
        let first_end = self.word_end(self.at);
        let generic = self.bytes.get(first_end) == Some(&b'<') && first_end < end;
        if generic {
            self.token(R::Generic, self.at, end);
        }
        while self.at < end {
            match self.bytes[self.at] {
                b'<' | b'>' => {
                    self.token(R::Operator, self.at, self.at + 1);
                    self.take(R::Bracket, self.at + 1);
                }
                b'[' | b']' => self.take(R::Bracket, self.at + 1),
                b',' => self.take(R::Comma, self.at + 1),
                _ if self.ident_start(self.at) => {
                    let next = self.word_end(self.at);
                    match keyword(&self.source[self.at..next]) {
                        Some(role) => self.take(role, next),
                        None if generic && next == first_end => self.name(R::GenericName, next),
                        None => self.name(R::Type, next),
                    }
                }
                _ => self.at = ascii::next_char(self.source, self.at),
            }
        }
    }

    fn class_parents(&mut self) {
        self.at = self.spaces(self.at);
        if self.byte() == Some(b'<') {
            self.ty(self.type_end(self.at));
        }
        for (word, parent, role) in [
            ("extends", R::Inheritance, R::Extends),
            ("implements", R::Interfaces, R::Implements),
        ] {
            self.at = self.spaces(self.at);
            if !self.source[self.at..].starts_with(word)
                || self.word_end(self.at) != self.at + word.len()
            {
                continue;
            }
            self.open(parent);
            self.take(role, self.at + word.len());
            loop {
                self.at = self.spaces(self.at);
                if !self.ident_start(self.at) {
                    break;
                }
                self.name(R::ParentType, self.word_end(self.at));
                self.at = self.spaces(self.at);
                if self.byte() != Some(b',') {
                    break;
                }
                self.take(R::Comma, self.at + 1);
            }
            self.close();
        }
    }

    fn body(&mut self, region: Region, role: R, close: R) {
        let start = self.spaces(self.at);
        if self.bytes.get(start) != Some(&b'{') {
            return;
        }
        self.at = start;
        self.open(role);
        self.take(R::Brace, start + 1);
        self.region(region);
        self.close();
        self.consume(b'}', close);
    }

    pub(super) fn closure_parameters(&mut self) {
        // Only commit once an arrow follows a possible parameter list.
        let rest = &self.bytes[self.at..];
        let prefix = rest
            .iter()
            .take(256)
            .take_while(|&&byte| {
                byte.is_ascii_alphanumeric()
                    || matches!(
                        byte,
                        b' ' | b'\t' | b'_' | b'$' | b',' | b'<' | b'>' | b'[' | b']' | 128..
                    )
            })
            .count();
        if rest[prefix..].starts_with(b"->") {
            self.parameters(true);
            if self.bytes[self.at..].starts_with(b"->") {
                self.take(R::Arrow, self.at + 2);
            }
        }
    }

    fn parameters(&mut self, closure: bool) {
        self.open(if closure {
            R::ClosureParameters
        } else {
            R::Parameters
        });
        while self.at < self.bytes.len() && self.byte() != Some(b')') {
            self.open(if closure {
                R::ClosureParameter
            } else {
                R::Parameter
            });
            self.at = self.spaces(self.at);
            let mut typed = false;
            while self.ident_start(self.at) {
                let end = self.word_end(self.at);
                let ty_end = self.type_end(end);
                let after = self.spaces(ty_end);
                if self.ident_start(after) {
                    typed = keyword(&self.source[self.at..end]).is_none() && ty_end == end;
                    self.ty(ty_end);
                    self.at = after;
                } else {
                    if typed {
                        self.token(R::Binding, self.at, end);
                    }
                    self.name(R::ParameterName, end);
                    self.at = self.spaces(end);
                    break;
                }
            }
            if self.byte() == Some(b'=') {
                self.open(R::ParameterDefault);
                self.take(R::PlainAssignment, self.at + 1);
                self.region(Region::DefaultValue);
                self.close();
            }
            self.close();
            if self.byte() != Some(b',') {
                break;
            }
            self.take(R::Comma, self.at + 1);
        }
        self.close();
    }
}
