//! A forward scanner with a bounded stack of unmatched delimiters. Each
//! group saves its outer declaration context. Preprocessor lines use a
//! separate context so unmatched parentheses in macro bodies cannot leak.

mod directive;
mod literal;
mod word;

use super::*;
use crate::{ascii, code};

const MAX_DEPTH: usize = 128;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Prev {
    #[default]
    Start,
    Defined,
    Condition,
    StaticAssert,
    TemplateCall,
    Lambda,
    Operand,
    Value,
    Member,
    Qualified,
    Type,
    TypeName,
    ReturnType,
    Namespace,
    Concept,
    Module,
    Alias,
    Tag,
    Base,
    Goto,
    Params,
    Method,
    MethodType,
    MethodParameter,
}

#[derive(Clone, Copy, Default)]
struct Context<'s> {
    tag: &'s str,
    prev: Prev,
    item: Option<Item>,
    head: bool,
    alias: bool,
    ternary: usize,
    message_call: bool,
    property: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Line {
    Code,
    Condition,
    Replacement,
}

struct Scanner<'s, 'out, S> {
    lang: CFamily,
    source: &'s str,
    b: &'s [u8],
    at: usize,
    line: Line,
    first: bool,
    template_line_end: usize,
    ctx: Context<'s>,
    stack: Vec<(Group, Context<'s>)>,
    sink: &'out mut S,
}

pub(super) fn scan<'s>(lang: CFamily, source: &'s str, sink: &mut impl Sink<Part<'s>>) {
    let mut scanner = Scanner::new(lang, source, sink);
    scanner.at = usize::from(source.starts_with('\u{feff}')) * '\u{feff}'.len_utf8();
    scanner.run();
}

impl<'s, 'out, S: Sink<Part<'s>>> Scanner<'s, 'out, S> {
    fn new(lang: CFamily, source: &'s str, sink: &'out mut S) -> Self {
        Self {
            lang,
            source,
            b: source.as_bytes(),
            at: 0,
            line: Line::Code,
            first: true,
            template_line_end: 0,
            ctx: Context::default(),
            stack: Vec::new(),
            sink,
        }
    }

    fn run(&mut self) {
        while self.at < self.b.len() {
            if self.line != Line::Code && matches!(self.b[self.at], b'\r' | b'\n') {
                break;
            }
            let before = self.at;
            self.step();
            debug_assert!(self.at > before);
        }
        while !self.stack.is_empty() {
            self.leave(0);
        }
        self.end_item();
    }

    fn group(&self) -> Option<Group> {
        self.stack.last().map(|f| f.0)
    }

    #[inline]
    fn byte(&self, at: usize) -> u8 {
        self.b.get(at).copied().unwrap_or_default()
    }

    fn spaces(&self, at: usize) -> usize {
        at + ascii::skip_spaces(&self.b[at..])
    }

    fn gap(&self, mut at: usize) -> usize {
        if self.line != Line::Code {
            return self.spaces(at);
        }
        while self.byte(at).is_ascii_whitespace() {
            at += 1;
        }
        at
    }

    fn line_break(&self, at: usize) -> usize {
        if self.b[at..].starts_with(b"\r\n") {
            at + 2
        } else {
            at + 1
        }
    }

    fn name_start(&self, at: usize) -> bool {
        let b = self.byte(at);
        b.is_ascii_alphabetic()
            || matches!(b, b'_' | b'$')
            || !b.is_ascii() && self.source[at..].starts_with(unicode_ident::is_xid_start)
    }

    fn word_end(&self, at: usize) -> usize {
        code::ident_end(self.source, at, b"$")
    }

    #[inline]
    fn token(&mut self, role: Role<'s>, start: usize, end: usize) {
        if start < end {
            self.sink.token(
                Part {
                    role,
                    replacement: self.line == Line::Replacement,
                },
                start..end,
            );
        }
    }

    #[inline]
    fn take(&mut self, role: Role<'s>, end: usize) {
        self.token(role, self.at, end);
        self.at = end;
    }

    fn open(&mut self, role: Role<'s>) {
        self.open_at(role, self.at);
    }

    fn open_at(&mut self, role: Role<'s>, start: usize) {
        self.sink.open(
            Part {
                role,
                replacement: self.line == Line::Replacement,
            },
            start,
        );
    }

    fn close(&mut self) {
        self.sink.close(self.at);
    }

    fn step(&mut self) {
        let at = self.at;
        let b = self.b[at];
        let next = self.byte(at + 1);
        match b {
            b' ' | b'\t' => {
                self.at = self.spaces(at);
                return;
            }
            b'\r' | b'\n' => {
                self.at = self.line_break(at);
                self.first = true;
                if matches!(self.ctx.item, Some(Item::Interface | Item::Implementation)) {
                    self.objc_body();
                }
                return;
            }
            b'\x0b' | b'\x0c' => {
                self.at += 1;
                return;
            }
            b'\\' if matches!(next, b'\n' | b'\r') => {
                self.token(Role::Continuation, at, at + 1);
                self.at = self.line_break(at + 1);
                return;
            }
            b'/' if matches!(next, b'/' | b'*') => {
                self.comment(next == b'/');
                return;
            }
            b'#' if self.first && self.line == Line::Code => {
                self.directive();
                return;
            }
            _ => {}
        }
        self.first = false;
        match b {
            b'0'..=b'9' => self.number(),
            b'.' if next.is_ascii_digit() => self.number(),
            b'"' | b'\'' => self.quoted(at),
            b'@' if self.lang.objc() => self.objc(),
            b'R' | b'u' | b'U' | b'L' if self.prefixed_string() => {}
            b'(' => {
                let group = match self.ctx.prev {
                    Prev::Method => Group::MethodType(false),
                    Prev::MethodParameter => Group::MethodType(true),
                    Prev::Defined => Group::Defined,
                    Prev::StaticAssert => Group::StaticAssert,
                    Prev::TemplateCall => Group::Call,
                    Prev::Lambda => Group::Params,
                    _ if self.ctx.message_call
                        || self.stack.is_empty() && self.line == Line::Code =>
                    {
                        Group::OuterParens
                    }
                    _ => Group::Parens,
                };
                self.enter(group, 1);
            }
            b'[' if next == b'['
                && (!self.lang.objc()
                    || self.ctx.prev == Prev::Start && self.looks_like_attribute()) =>
            {
                self.enter(Group::Attribute, 2);
            }
            b'[' if self.lang.cpp()
                && matches!(self.ctx.prev, Prev::Start | Prev::Operand)
                && self.lambda_capture() =>
            {
                self.enter(Group::Capture, 1)
            }
            b'[' if self.lang.objc() && matches!(self.ctx.prev, Prev::Start | Prev::Operand) => {
                self.enter(Group::Message, 1)
            }
            b'[' => self.enter(Group::Index, 1),
            b'{' => self.block(),
            b')' | b'}' | b']' => {
                let group = self.group();
                if group == Some(Group::Attribute) && b == b']' && next == b']' {
                    self.leave(2);
                } else if group.is_some_and(|g| g.closer() == b && !g.objc_body()) {
                    self.leave(1);
                } else {
                    self.take(
                        Role::Close(match b {
                            b']' => Group::Index,
                            b'}' => Group::Block(None),
                            _ => Group::Parens,
                        }),
                        at + 1,
                    );
                }
            }
            b'<' if self.lang == CFamily::Cuda && self.b[at..].starts_with(b"<<<") => {
                self.enter(Group::Launch, 3)
            }
            b'>' if self.group() == Some(Group::Launch) && self.b[at..].starts_with(b">>>") => {
                self.leave(3)
            }
            b'<' if self.ctx.item == Some(Item::Interface) && self.ctx.prev == Prev::Type => {
                if !S::SCOPES {
                    self.token(Role::Operator("<"), at, at + 1);
                }
                self.enter(Group::Protocols, 1)
            }
            b'>' if self.group() == Some(Group::Protocols) => {
                if !S::SCOPES {
                    self.token(Role::Operator(">"), at, at + 1);
                }
                self.leave(1)
            }
            b'<' if self.lang.cpp()
                && matches!(self.ctx.prev, Prev::Type | Prev::TemplateCall)
                && next != b'='
                && next != b'<' =>
            {
                self.enter(Group::Arguments, 1)
            }
            b'>' if matches!(
                self.group(),
                Some(Group::Template { .. } | Group::Arguments)
            ) =>
            {
                self.leave(1)
            }
            b';' => {
                self.end_item();
                self.take(Role::Semicolon, at + 1);
                self.ctx = Context::default();
            }
            b',' => {
                let role = if self.group() == Some(Group::PropertyAttributes) {
                    Role::PropertyComma
                } else {
                    Role::Comma
                };
                self.take(role, at + 1);
                self.ctx.prev = Prev::Start;
            }
            b'-' | b'+'
                if self.lang.objc()
                    && self.ctx.prev == Prev::Start
                    && self.byte(self.spaces(at + 1)) == b'('
                    && self.group().is_some_and(Group::objc_body) =>
            {
                let method = Item::Method {
                    definition: self.group() == Some(Group::Block(Some(Item::Implementation))),
                };
                self.begin_item(method);
                self.head(method);
                self.take(Role::MethodMark, at + 1);
                self.ctx.prev = Prev::Method;
            }
            _ if self.name_start(at) => self.word(),
            _ => self.operator(),
        }
    }

    fn begin_item(&mut self, item: Item) {
        self.end_item();
        self.ctx.item = Some(item);
        // Declaration state also drives Zed names, but only TextMate wraps them.
        if !S::SCOPES {
            return;
        }
        let mut start = self.at;
        if item == Item::Assignment {
            // The assignment layer includes indentation on the declaration line.
            while start > 0 && matches!(self.b[start - 1], b' ' | b'\t') {
                start -= 1;
            }
        }
        self.open_at(Role::Item(item), start);
    }

    fn head(&mut self, item: Item) {
        if S::SCOPES && !self.ctx.head {
            self.open(Role::Head(item));
        }
        self.ctx.head = true;
    }

    fn end_head(&mut self) {
        if S::SCOPES && self.ctx.head {
            self.close();
        }
        self.ctx.head = false;
    }

    fn end_item(&mut self) {
        self.end_head();
        if self.ctx.message_call {
            self.close();
            self.ctx.message_call = false;
        }
        if S::SCOPES && self.ctx.item.is_some() {
            self.close();
        }
        self.ctx.item = None;
    }

    // In Objective-C++ a square bracket can also start a message send.
    // Require a following parameter list or body before treating it as a lambda.
    fn lambda_capture(&self) -> bool {
        let rest = &self.b[self.at + 1..];
        let Some(end) = memchr::memchr(b']', &rest[..rest.len().min(128)]) else {
            return false;
        };
        matches!(self.byte(self.spaces(self.at + 2 + end)), b'(' | b'{')
    }

    fn block(&mut self) {
        if matches!(self.ctx.item, Some(Item::Interface | Item::Implementation)) {
            self.objc_body();
        }
        // A braced initializer or lambda does not end the enclosing assignment.
        let item = self.ctx.item.filter(|i| *i != Item::Assignment);
        match item {
            Some(Item::Method { .. }) => self.end_head(),
            Some(item) => self.head(item),
            None if self.lang.objc() && self.group().is_some_and(Group::in_block) => {
                self.enter(Group::NestedBlock, 1);
                return;
            }
            None => {}
        }
        self.enter(Group::Block(item), 1);
    }

    fn objc_body(&mut self) {
        let group = Group::Block(self.ctx.item);
        self.enter(group, 0);
    }

    fn enter(&mut self, group: Group, width: usize) {
        if let Group::Block(Some(item)) = group {
            self.take(Role::Open(group), self.at + width);
            self.end_head();
            if self.stack.len() >= MAX_DEPTH {
                self.end_item();
                return;
            }
            self.open(Role::Body(item));
            self.stack.push((group, std::mem::take(&mut self.ctx)));
        } else {
            self.open(Role::Group(group));
            self.enter_open(group, width);
        }
    }

    // Calls include the callee in their TextMate parent. Declarations can
    // also start their outer layer before the parameter list opens.
    fn enter_open(&mut self, group: Group, width: usize) {
        self.take(Role::Open(group), self.at + width);
        if S::SCOPES && matches!(group, Group::Template { isolated: true }) {
            self.open(Role::Group(group));
        }
        if self.stack.len() >= MAX_DEPTH {
            self.close();
            return;
        }
        if S::SCOPES && group == Group::Params {
            self.open(Role::Parameters);
        }
        let outer = std::mem::take(&mut self.ctx);
        self.stack.push((group, outer));
    }

    fn leave(&mut self, width: usize) {
        self.end_item();
        let (group, outer) = self.stack.pop().unwrap();
        if S::SCOPES && group == Group::Params {
            self.close();
        }
        if S::SCOPES && matches!(group, Group::Template { isolated: true }) {
            self.close();
            self.take(Role::Close(group), self.at + width);
        } else {
            self.take(Role::Close(group), self.at + width);
            self.close();
        }
        self.ctx = outer;
        match group {
            Group::Block(item) => {
                if item.is_some() {
                    if matches!(
                        item,
                        Some(Item::Struct | Item::Class | Item::Union | Item::Enum)
                    ) && self.lang.cpp()
                        && self.byte(self.at) == b';'
                    {
                        self.take(Role::Semicolon, self.at + 1);
                        self.ctx.alias = false;
                    }
                    self.end_item();
                }
                self.ctx.prev = if self.ctx.alias {
                    Prev::Type
                } else {
                    Prev::Start
                };
            }
            Group::NestedBlock => self.ctx.prev = Prev::Start,
            Group::Parens | Group::OuterParens if self.ctx.prev == Prev::Condition => {
                self.ctx.prev = Prev::Start;
            }
            Group::Capture => self.ctx.prev = Prev::Lambda,
            Group::MethodType(_) => {
                if self.ctx.prev == Prev::Method {
                    self.ctx.prev = Prev::MethodType;
                }
            }
            Group::Template { .. }
            | Group::Attribute
            | Group::PropertyAttributes
            | Group::GnuAttribute => self.ctx.prev = Prev::Start,
            Group::Arguments if self.ctx.prev == Prev::TemplateCall => {}
            Group::Arguments => self.ctx.prev = Prev::Type,
            Group::Launch => self.ctx.prev = Prev::TemplateCall,
            Group::Params => self.ctx.prev = Prev::Params,
            _ => self.ctx.prev = Prev::Value,
        }
    }

    fn operator(&mut self) {
        let at = self.at;
        let bytes = &self.b[at..];
        let len = match bytes {
            [b'<', b'=', b'>', ..] | [b'-', b'>', b'*', ..] if self.lang.cpp() => 3,
            [b'<', b'<', b'=', ..] | [b'>', b'>', b'=', ..] | [b'.', b'.', b'.', ..] => 3,
            [b':', b':', ..] | [b'.', b'*', ..] if self.lang.cpp() => 2,
            [
                b'+' | b'-' | b'*' | b'/' | b'%' | b'&' | b'|' | b'^' | b'=' | b'!' | b'<' | b'>',
                b'=',
                ..,
            ]
            | [b'-', b'>', ..]
            | [b'#', b'#', ..] => 2,
            [a, b, ..] if a == b && matches!(a, b'+' | b'-' | b'&' | b'|' | b'<' | b'>') => 2,
            [
                b'+' | b'-' | b'*' | b'/' | b'%' | b'&' | b'|' | b'^' | b'=' | b'!' | b'<' | b'>'
                | b':' | b'~' | b'?' | b'.' | b'#',
                ..,
            ] => 1,
            _ => {
                self.at = ascii::next_char(self.source, at);
                return;
            }
        };
        let op = &self.source[at..at + len];
        let mut role = Role::Operator(op);
        self.ctx.prev = match op {
            "::" if self.ctx.prev == Prev::ReturnType => Prev::ReturnType,
            "::" => {
                if self.group() == Some(Group::Params) && !self.lang.objc() {
                    role = Role::ParameterScope;
                }
                Prev::Qualified
            }
            "->" if self.ctx.prev == Prev::Params && self.lang.cpp() => {
                role = Role::Arrow;
                Prev::ReturnType
            }
            "." if self.ctx.prev == Prev::Module => Prev::Module,
            "." | "->" | ".*" | "->*" => Prev::Member,
            "?" => {
                self.ctx.ternary += 1;
                Prev::Operand
            }
            ":" if self.ctx.ternary > 0 => {
                self.ctx.ternary -= 1;
                Prev::Operand
            }
            ":" if self.group() == Some(Group::Dictionary) => {
                role = Role::DictionaryColon;
                Prev::Operand
            }
            ":" if matches!(self.ctx.item, Some(Item::Method { .. })) => {
                role = Role::MethodColon;
                Prev::MethodParameter
            }
            ":" if self.group() == Some(Group::Message) => {
                role = Role::MessageColon;
                Prev::Operand
            }
            ":" if matches!(
                self.ctx.item,
                Some(
                    Item::Class
                        | Item::Struct
                        | Item::Interface
                        | Item::Implementation
                        | Item::Enum
                )
            ) =>
            {
                role = Role::Inheritance;
                Prev::Base
            }
            ":" => {
                role = Role::Colon;
                Prev::Start
            }
            "*" | "&" | "&&" if self.ctx.prev == Prev::Type => {
                role = Role::Pointer;
                Prev::Type
            }
            "=" if self.ctx.prev == Prev::Alias => Prev::TypeName,
            "=" if self.ctx.item == Some(Item::Assignment) => {
                self.token(Role::Item(Item::Assignment), at, at + len);
                Prev::Operand
            }
            _ => Prev::Operand,
        };
        self.take(role, at + len);
    }
}

impl Group {
    fn in_block(self) -> bool {
        matches!(self, Self::Block(_) | Self::NestedBlock) && !self.objc_body()
    }

    fn objc_body(self) -> bool {
        matches!(
            self,
            Self::Block(Some(Item::Interface | Item::Implementation))
        )
    }

    fn closer(self) -> u8 {
        match self {
            Self::Block(_) | Self::NestedBlock | Self::Dictionary => b'}',
            Self::Index | Self::Message | Self::Capture => b']',
            Self::Attribute
            | Self::Template { .. }
            | Self::Arguments
            | Self::Launch
            | Self::Protocols => 0,
            _ => b')',
        }
    }
}
