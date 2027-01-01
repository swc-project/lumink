//! Declaration headers end at '=' or '->'. Inside a header the same words
//! can be parameters, type names or patterns. No symbol table is needed.

use super::{Part, Role, Scanner, Sink};
use crate::ascii::{line_end, next_char};

#[derive(Clone, Copy, Eq, PartialEq)]
enum Header {
    Let,
    Use,
    Member,
    Signature,
    Type,
    Lambda,
    Destructure,
}

impl<S: Sink<Part>> Scanner<'_, S> {
    pub(super) fn section(&mut self, start: usize, end: usize, import: bool) -> usize {
        self.open(if import { Role::Import } else { Role::Section }, start);
        let mut name = self.space(end);
        let first = self.ident(name);
        if import && &self.src[name..first] == "type" {
            self.token(Role::KeywordGroup, start, first);
            self.token(Role::KeywordWord, start, end);
            self.token(Role::KeywordWord, name, first);
            name = self.space(first);
        } else {
            self.token(Role::Keyword, start, end);
        }
        let first = self.ident(name);
        match &self.src[name..first] {
            "private" | "internal" | "public" | "rec" | "type" => {
                self.token(Role::Modifier, name, first);
                name = self.space(first);
            }
            _ => {}
        }
        let mut at = self.path_end(self.ident(name));
        if name < at {
            self.token(Role::Type, name, at);
            self.token(Role::Namespace, name, at);
            if !import {
                self.token(Role::Section, name, self.space(at));
            }
            let mut pos = name;
            while pos < at {
                let id = self.ident(pos);
                if import {
                    self.token(
                        if pos == name {
                            Role::Section
                        } else {
                            Role::ImportSegment
                        },
                        pos,
                        id,
                    );
                }
                if id < at && self.bytes[pos].is_ascii_uppercase() {
                    self.token(Role::Type, pos, id);
                } else if pos > name && id == at {
                    self.token(Role::Property, pos, id);
                }
                self.token(Role::Type, pos, id);
                self.token(Role::Namespace, pos, id);
                if id == at {
                    break;
                }
                self.token(Role::Dot, id, id + 1);
                if import {
                    self.token(Role::ImportSeparator, id, id + 1);
                }
                pos = id + 1;
            }
            at = self.space(at);
        }
        if !import && self.bytes.get(at) == Some(&b'=') {
            self.token(Role::Operator, at, at + 1);
            at += 1;
        }
        self.out.close(at);
        at
    }

    pub(super) fn header(&mut self, start: usize, end: usize) -> usize {
        let mut head = end;
        let first = &self.src[start..end];
        let next = self.space(end);
        let next_end = self.ident(next);
        let mut kind = match first {
            "type" => Header::Type,
            "fun" => Header::Lambda,
            "use" | "use!" => Header::Use,
            "member" | "override" | "default" => Header::Member,
            "val" => Header::Signature,
            "static" | "abstract" => match &self.src[next..next_end] {
                "member" => Header::Member,
                "let" => Header::Let,
                "val" => Header::Signature,
                _ => {
                    self.token(Role::Keyword, start, end);
                    return end;
                }
            },
            _ => Header::Let,
        };
        self.open(
            match kind {
                Header::Type => Role::TypeDecl,
                Header::Lambda => Role::Lambda,
                _ => Role::Binding,
            },
            start,
        );
        if matches!(first, "static" | "abstract")
            || matches!(&self.src[next..next_end], "inline" | "mutable")
            || (kind == Header::Member && &self.src[next..next_end] == "val")
        {
            head = next_end;
        }
        self.token(Role::KeywordGroup, start, head);
        let bang = usize::from(first.ends_with('!'));
        self.token(Role::KeywordWord, start, end - bang);
        if bang != 0 {
            self.token(Role::KeywordWord, end - bang, end);
        }
        if head != end {
            self.token(Role::KeywordWord, next, head);
        }
        let mut at = head;
        if kind != Header::Lambda {
            loop {
                let name = self.space(at);
                let word = self.ident(name);
                match &self.src[name..word] {
                    "rec" | "inline" | "mutable" => {
                        self.token(Role::KeywordGroup, at, word);
                        self.token(Role::KeywordWord, name, word);
                    }
                    "private" | "public" | "internal" => self.token(Role::Modifier, name, word),
                    _ => {
                        at = self.binding_name(name, word, kind);
                        if kind == Header::Let && (at == name || self.bytes.get(at) == Some(&b','))
                        {
                            kind = Header::Destructure;
                        }
                        break;
                    }
                }
                at = word;
            }
        }
        at = self.parameters(at, kind);
        self.out.close(at);
        at
    }

    fn binding_name(&mut self, start: usize, end: usize, kind: Header) -> usize {
        if end == start {
            return self
                .operator_name(start)
                .map_or(start, |end| self.space(end));
        }
        let mut name = start;
        let mut at = end;
        if kind == Header::Member && self.bytes.get(at) == Some(&b'.') {
            name = at + 1;
            at = self.ident(name);
        }
        if kind != Header::Use {
            self.token(
                if kind == Header::Type {
                    Role::TypeSpan
                } else {
                    Role::BindingName
                },
                start,
                at,
            );
        }
        if name > start {
            self.token(Role::Receiver, start, end);
            if self.bytes[start..end].iter().all(|&c| c == b'_') {
                self.token(Role::Wildcard, start, end);
                self.token(Role::Wildcard, start, end);
            }
            self.token(Role::Dot, end, name);
        }
        if at > name {
            match kind {
                Header::Type => self.token(Role::Type, name, at),
                Header::Use => self.token(Role::Variable, name, at),
                Header::Signature => self.token(Role::Property, name, at),
                Header::Let => self.function_name(name, at),
                _ => self.token(Role::Function, name, at),
            }
        }
        at
    }

    // Zed repeats a named function once per simple parameter. In a lambda
    // it repeats the first name of each consecutive run of simple parameters.
    fn function_name(&mut self, start: usize, end: usize) {
        if S::SCOPES {
            return;
        }
        let (count, _) = self.parameter_count(self.space(end), false);
        for _ in 0..count.max(1) {
            self.token(Role::Function, start, end);
        }
    }

    fn parameter_count(&self, mut at: usize, contiguous: bool) -> (usize, usize) {
        let mut count = 0;
        while let Some(&c) = self.bytes.get(at) {
            let name = if c == b'(' { self.space(at + 1) } else { at };
            at = self.ident(name);
            if at == name && (c != b'(' || contiguous) {
                break;
            }
            let mut simple = at > name && &self.src[name..at] != "_";
            if c == b'(' {
                let mut depth = 1;
                while let Some(&b) = self.bytes.get(at) {
                    match b {
                        b'\n' | b'\r' | b'=' | b'}' => break,
                        b'/' if self.bytes.get(at + 1) == Some(&b'/') => break,
                        b'(' => depth += 1,
                        b',' => simple = false,
                        b')' => depth -= 1,
                        _ => {}
                    }
                    at += 1;
                    if depth == 0 {
                        break;
                    }
                }
            }
            if contiguous && !simple {
                break;
            }
            count += usize::from(simple);
            at = self.space(at);
        }
        (count, at)
    }

    fn operator_name(&mut self, start: usize) -> Option<usize> {
        if self.bytes.get(start) != Some(&b'(') {
            return None;
        }
        let mut at = start + 1;
        let active = self.bytes.get(at) == Some(&b'|');
        while let Some(&c) = self.bytes.get(at) {
            if c == b')' {
                break;
            }
            if !(super::symbol(c) || active && (c.is_ascii_alphanumeric() || c == b'_')) {
                return None;
            }
            at += 1;
        }
        if at == start + 1 || self.bytes.get(at) != Some(&b')') {
            return None;
        }
        if active {
            self.token(Role::Function, start, at + 1);
            self.token(Role::Symbol, start, start + 1);
            let mut pos = start + 1;
            while pos < at {
                let id = self.ident(pos);
                if id != pos {
                    self.token(Role::Parameters, pos, id);
                    pos = id;
                } else {
                    self.token(Role::Symbol, pos, pos + 1);
                    pos += 1;
                }
            }
        } else {
            self.function_name(start, at + 1);
            self.token(Role::Bracket, start, start + 1);
            self.token(Role::Operator, start + 1, at);
            if &self.src[start + 1..at] == "*" {
                self.token(Role::Compound, start + 1, at);
            }
            self.token(Role::Bracket, at, at + 1);
            return Some(at + 1);
        }
        self.token(Role::Symbol, at, at + 1);
        Some(at + 1)
    }

    fn parameters(&mut self, mut at: usize, kind: Header) -> usize {
        let mut typed = false;
        let mut parens = 0usize;
        let mut generics = 0usize;
        let mut first = true;
        let mut tuple = false;
        let mut copies = 0;
        let mut run_end = 0;
        while let Some(&c) = self.bytes.get(at) {
            if !S::SCOPES && kind == Header::Lambda && parens == 0 && at >= run_end {
                (copies, run_end) = self.parameter_count(self.space(at), true);
            }
            match c {
                b'\n' | b'\r' | b'}' => break,
                b'/' if self.bytes.get(at + 1) == Some(&b'/') => break,
                b'=' => {
                    self.token(Role::Operator, at, at + 1);
                    return at + 1;
                }
                b'-' if self.bytes.get(at + 1) == Some(&b'>') => {
                    if kind == Header::Lambda && parens == 0 {
                        self.token(Role::Arrow, at, at + 2);
                        return at + 2;
                    }
                    self.token(Role::Assign, at, at + 2);
                    typed = true;
                    at += 2;
                }
                b'(' if self.bytes[at..].starts_with(b"(*")
                    && !self.bytes[at..].starts_with(b"(*)") =>
                {
                    at = self.block_comment(at);
                }
                b'(' if self.bytes.get(at + 1) == Some(&b')') => {
                    self.token(Role::Unit, at, at + 2);
                    self.token(Role::Fence, at, at + 2);
                    at += 2;
                }
                b'(' => {
                    let name = self.ident(self.space(at + 1));
                    tuple = self.bytes.get(self.space(name)) == Some(&b',');
                    self.token(Role::Bracket, at, at + 1);
                    parens += 1;
                    at += 1;
                }
                b')' => {
                    if parens == 0 {
                        break;
                    }
                    self.token(Role::Bracket, at, at + 1);
                    parens -= 1;
                    tuple = false;
                    typed = kind == Header::Signature;
                    at += 1;
                }
                b'<' | b'>' => {
                    if c == b'<' {
                        generics += 1;
                    } else {
                        generics = generics.saturating_sub(1);
                    }
                    self.token(Role::Operator, at, at + 1);
                    at += 1;
                }
                b':' | b',' => {
                    typed = c == b':';
                    self.token(Role::Delimiter, at, at + 1);
                    at += 1;
                }
                b' ' | b'\t' if typed && kind == Header::Type && parens > 0 => {
                    let next = self.space(at);
                    self.open(Role::TypeSpan, at);
                    at = self.type_words(next, false);
                    self.out.close(at);
                }
                b' ' | b'\t' if !S::SCOPES || typed || generics > 0 || !first => {
                    at = self.space(at)
                }
                _ if typed || generics > 0 => {
                    let end = self.type_words(at, true);
                    if end > at {
                        at = end;
                    } else {
                        let next = next_char(self.src, at);
                        self.token(Role::Operator, at, next);
                        at = next;
                    }
                }
                _ => {
                    at = self.parameter_names(at, kind, first, tuple, copies);
                    copies = 0;
                }
            }
            first = false;
        }
        at
    }

    fn parameter_names(
        &mut self,
        at: usize,
        kind: Header,
        first: bool,
        tuple: bool,
        copies: usize,
    ) -> usize {
        let mut pos = self.space(at);
        let mut id = self.ident(pos);
        if id == pos && at == pos {
            let next = next_char(self.src, at);
            self.token(Role::Symbol, at, next);
            return next;
        }
        if id == pos {
            if first && matches!(self.bytes.get(pos), Some(b'(' | b':')) {
                self.token(Role::Parameters, at, pos);
            }
            return pos;
        }
        if !S::SCOPES {
            if &self.src[pos..id] == "_" {
                return id;
            }
            if tuple {
                self.token(Role::Variable, pos, id);
            }
            let role = if kind == Header::Destructure {
                Role::Function
            } else {
                Role::Parameter
            };
            for _ in 0..copies.max(1) {
                self.token(role, pos, id);
            }
            return id;
        }
        while id > pos {
            pos = self.space(id);
            id = self.ident(pos);
        }
        self.token(Role::Parameters, at, pos);
        pos
    }

    // TextMate uses a single run for 'T list. Zed retains the long identifier
    // and the leaf captures within each type expression.
    pub(super) fn type_words(&mut self, start: usize, styled: bool) -> usize {
        let mut at = start;
        if styled {
            self.open(Role::TypeSpan, start);
        }
        loop {
            let sigil = matches!(self.bytes.get(at), Some(b'\'' | b'^'));
            let name = at + usize::from(sigil);
            let id = self.ident(name);
            if id == name
                || at > start
                    && matches!(
                        &self.src[name..id],
                        "as" | "when" | "in" | "do" | "with" | "of"
                    )
            {
                break;
            }
            let end = self.path_end(id);
            self.token(Role::Type, at, end);
            if !sigil {
                let mut pos = at;
                while pos < end {
                    let next = self.ident(pos);
                    if next < end && self.bytes[pos].is_ascii_uppercase() {
                        self.token(Role::Type, pos, next);
                    }
                    if pos != at && next == end {
                        self.token(Role::Property, pos, next);
                    }
                    self.token(Role::Type, pos, next);
                    if next == end {
                        break;
                    }
                    self.token(Role::Dot, next, next + 1);
                    pos = next + 1;
                }
            }
            if !styled {
                return end;
            }
            at = self.space(end);
            if at == end {
                break;
            }
        }
        if styled {
            self.out.close(at);
        }
        at
    }

    pub(super) fn attribute(&mut self, start: usize) -> usize {
        self.token(Role::Fence, start, start + 2);
        self.token(Role::AttributeGroup, start, start + 2);
        let mut at = start + 2;
        let mut name = true;
        self.open(Role::AttributeGroup, at);
        while let Some(&c) = self.bytes.get(at) {
            match c {
                b'>' if self.bytes.get(at + 1) == Some(&b']') => {
                    self.out.close(at);
                    self.token(Role::Fence, at, at + 2);
                    self.token(Role::AttributeGroup, at, at + 2);
                    return at + 2;
                }
                b'\n' | b'\r' => break,
                b' ' | b'\t' => at = self.space(at),
                b'(' | b')' => {
                    self.token(Role::Bracket, at, at + 1);
                    at += 1;
                }
                b';' | b':' | b',' => {
                    name = c != b',';
                    self.token(Role::Delimiter, at, at + 1);
                    at += 1;
                }
                b'0'..=b'9' => at = self.number(at),
                b'"' => at = self.string(at, at),
                _ => {
                    let end = self.ident(at);
                    if end == at {
                        at = next_char(self.src, at);
                        continue;
                    }
                    if name {
                        self.token(Role::Attribute, at, end);
                        self.token(Role::Attribute, at, end);
                    }
                    name = false;
                    at = end;
                }
            }
        }
        self.out.close(at);
        at
    }

    pub(super) fn directive(&mut self, start: usize) -> usize {
        let end = self.ident(start + 1);
        let directive = &self.src[start + 1..end];
        if directive.is_empty() && self.bytes.get(end) == Some(&b'!') {
            let line = end + line_end(&self.bytes[end..]);
            self.token(Role::Directive, start, line);
            return line;
        }
        let at = self.space(end);
        self.token(Role::Directive, start, at);
        if matches!(
            directive,
            "if" | "elif" | "elseif" | "else" | "endif" | "light" | "nowarn" | "warnon"
        ) {
            self.token(Role::Conditional, start, end);
        }
        if matches!(directive, "if" | "elif" | "elseif") {
            return at + line_end(&self.bytes[at..]);
        }
        at
    }
}
