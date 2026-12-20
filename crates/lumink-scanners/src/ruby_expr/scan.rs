use crate::{ascii, code, projection::Sink};

use super::{Fragment as F, closer};

pub(super) const MAX_DEPTH: u8 = 32;

pub(super) struct Scanner<'a, S> {
    pub source: &'a str,
    pub bytes: &'a [u8],
    pub at: usize,
    pub sink: &'a mut S,
}

pub(super) fn expression(
    source: &str,
    at: usize,
    close: Option<u8>,
    sink: &mut impl Sink<F>,
) -> usize {
    let mut scanner = Scanner {
        source,
        bytes: source.as_bytes(),
        at,
        sink,
    };
    scanner.code(close, 0);
    scanner.at
}

// Only an operand position can start a slash literal. A selector can be
// followed by a method named after a keyword (e.g. user.class).
#[derive(Clone, Copy, Eq, PartialEq)]
enum Context {
    Operand,
    AfterValue,
    Member,
    Definition,
    Block,
}

impl<S: Sink<F>> Scanner<'_, S> {
    pub(super) fn rest(&self) -> &[u8] {
        &self.bytes[self.at..]
    }

    pub(super) fn take(&mut self, part: F, end: usize) {
        self.sink.token(part, self.at..end);
        self.at = end;
    }

    // Group matching is iterative. Only nested interpolations and calls
    // with their own enclosing TextMate scopes need bounded recursion.
    pub(super) fn code(&mut self, close: Option<u8>, depth: u8) {
        let mut context = Context::Operand;
        let mut nesting = 0usize;
        while let Some(&ch) = self.bytes.get(self.at) {
            if Some(ch) == close {
                if nesting == 0 {
                    return;
                }
                nesting -= 1;
            } else if close.is_some() && closer(ch) == close {
                nesting += 1;
            }
            let start = self.at;
            context = match ch {
                b' ' | b'\t' => {
                    self.at += ascii::skip_spaces(self.rest());
                    context
                }
                b'\n' | b'\r' => {
                    self.at += 1;
                    Context::Operand
                }
                b'#' => {
                    self.take(F::Comment, start + ascii::line_end(self.rest()));
                    self.sink.token(F::CommentMark, start..start + 1);
                    Context::Operand
                }
                b'@' | b'$' => {
                    self.variable(start);
                    Context::AfterValue
                }
                b'0'..=b'9' => {
                    let end = code::number_end(self.bytes, start, false);
                    self.take(F::Number, end);
                    Context::AfterValue
                }
                b'\'' | b'"' | b'\x60' => {
                    self.quoted(ch, depth);
                    Context::AfterValue
                }
                b'/' if matches!(context, Context::Operand | Context::Block)
                    && !self.rest().starts_with(b"/=") =>
                {
                    self.quoted(ch, depth);
                    Context::AfterValue
                }
                b'%' if self.percent_literal(context == Context::Operand, depth) => {
                    Context::AfterValue
                }
                b':' if self.symbol() => Context::AfterValue,
                b'|' if context == Context::Block => {
                    self.parameters();
                    Context::Operand
                }
                _ if identifier_start(self.source, self.at) => self.word(context, depth),
                _ => self.punctuation(),
            };
            debug_assert!(self.at > start);
        }
    }

    pub(super) fn variable(&mut self, start: usize) {
        let (role, width) = match self.rest() {
            [b'@', b'@', ..] => (F::ClassVariable, 2),
            [b'@', ..] => (F::Instance, 1),
            [b'$', b'0'..=b'9', ..] => (F::GlobalSpecial, 1),
            [b'$', b, ..] if b.is_ascii_punctuation() && *b != b'_' => (F::GlobalSpecial, 1),
            _ => (F::Global, 1),
        };
        let name = self.at + width;
        let end = if matches!(role, F::GlobalSpecial) {
            name + 1
        } else {
            code::ident_end(self.source, name, b"")
        };
        self.sink.token(role, start..end);
        self.sink.token(F::Sigil, start..name);
        self.at = end;
    }

    fn symbol(&mut self) -> bool {
        let name = self.at + 1;
        if !identifier_start(self.source, name) {
            return false;
        }
        let end = self.name_end(name);
        self.sink.token(F::Symbol, self.at..end);
        self.take(F::SymbolMark, name);
        self.at = end;
        true
    }

    fn name_end(&self, start: usize) -> usize {
        let end = code::ident_end(self.source, start, b"");
        match self.bytes.get(end..) {
            Some([b'!', b'=', ..]) => end,
            Some([b'?' | b'!', ..]) => end + 1,
            _ => end,
        }
    }

    fn word(&mut self, before: Context, depth: u8) -> Context {
        let start = self.at;
        let end = self.name_end(start);
        let word = &self.source[start..end];
        let tail = &self.bytes[end..];
        if tail.starts_with(b":") && !tail.starts_with(b"::") && before != Context::Member {
            self.sink.open(F::Key, start);
            self.take(F::KeyName, end);
            self.take(F::KeyColon, end + 1);
            self.sink.close(self.at);
            return Context::Operand;
        }
        if before == Context::Definition && !matches!(word, "self") {
            self.take(F::Definition, end);
            return Context::AfterValue;
        }
        if let Some(role) = keyword(word)
            && (before != Context::Member
                || matches!(
                    role,
                    F::SpecialMethod | F::Raise | F::Visibility | F::Include
                ))
        {
            if before == Context::Member {
                self.take(F::SpecialMethod, end);
                return Context::AfterValue;
            }
            self.take(role, end);
            return match role {
                F::Boolean | F::Nil | F::SelfRef | F::Super | F::BuiltinConstant | F::End => {
                    Context::AfterValue
                }
                F::Do => Context::Block,
                F::Declare => Context::Definition,
                _ => Context::Operand,
            };
        }
        let paren = tail.starts_with(b"(");
        if word.starts_with(char::is_uppercase) && !paren {
            self.take(
                if tail.starts_with(b"::") || tail.starts_with(b".") {
                    F::Namespace
                } else {
                    F::Constant
                },
                end,
            );
            if word
                .bytes()
                .all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == b'_')
            {
                self.sink.token(F::Uppercase, start..end);
            }
        } else if before == Context::Member || paren {
            self.sink.open(F::Call, start);
            self.take(F::Method, end);
            if paren && before != Context::Member && depth < MAX_DEPTH {
                self.take(F::Parenthesis, end + 1);
                self.code(Some(b')'), depth + 1);
                if self.rest().starts_with(b")") {
                    self.take(F::Parenthesis, self.at + 1);
                }
            }
            self.sink.close(self.at);
        } else {
            let argument = end + ascii::skip_spaces(tail);
            let next = &self.bytes[argument..];
            let role = match next {
                [b'=', b'=' | b'~' | b'>', ..] => F::Name,
                [b'=', ..] => F::AssignmentName,
                [b'@' | b'$' | b'"' | b'\'' | b':' | b'0'..=b'9', ..]
                    if next.len() < tail.len() =>
                {
                    F::Command
                }
                _ if before == Context::Operand
                    && argument > end
                    && identifier_start(self.source, argument)
                    && keyword(&self.source[argument..self.name_end(argument)]).is_none() =>
                {
                    F::Command
                }
                _ => F::Name,
            };
            self.take(role, end);
        }
        Context::AfterValue
    }

    fn parameters(&mut self) {
        self.sink.open(F::Parameters, self.at);
        self.take(F::Bar, self.at + 1);
        while let Some(&b) = self.bytes.get(self.at) {
            match b {
                b'|' => {
                    self.take(F::Bar, self.at + 1);
                    break;
                }
                b' ' | b'\t' => self.at += ascii::skip_spaces(self.rest()),
                b',' | b';' => self.take(F::ParameterSeparator, self.at + 1),
                b'*' | b'&' => self.take(F::Arithmetic, self.at + 1),
                _ if identifier_start(self.source, self.at) => {
                    self.take(F::Parameter, code::ident_end(self.source, self.at, b""));
                }
                _ => break,
            }
        }
        self.sink.close(self.at);
    }

    fn punctuation(&mut self) -> Context {
        use Context::*;
        let (part, width, next) = match self.rest() {
            [b'(', ..] => (F::Parenthesis, 1, Operand),
            [b')', ..] => (F::Parenthesis, 1, AfterValue),
            [b'[', ..] => (F::ArrayStart, 1, Operand),
            [b']', ..] => (F::ArrayEnd, 1, AfterValue),
            [b'{', ..] => (F::BraceStart, 1, Block),
            [b'}', ..] => (F::BraceEnd, 1, AfterValue),
            [b':', b':', ..] => (F::Path, 2, Member),
            [b':', ..] => (F::Colon, 1, Operand),
            [b',', ..] => (F::Comma, 1, Operand),
            [b';', ..] => (F::Semicolon, 1, Operand),
            [b'.', b'.', b'.', ..] => (F::Other, 3, Operand),
            [b'.', b'.', ..] => (F::Other, 2, Operand),
            [b'.', ..] => (F::Dot, 1, Member),
            [b'&', b'.', ..] => (F::Logical, 2, Member),
            [b'=', b'>', ..] => (F::Arrow, 2, Operand),
            [b'=', b'=', b'=', ..] | [b'<', b'=', b'>', ..] => (F::Compare, 3, Operand),
            [b'!' | b'=', b'=' | b'~', ..] | [b'<' | b'>', b'=', ..] => (F::Compare, 2, Operand),
            [b'&' | b'|' | b'*' | b'<' | b'>', b, b'=', ..] if *b == self.bytes[self.at] => {
                (F::Compound, 3, Operand)
            }
            [
                b'+' | b'-' | b'*' | b'/' | b'%' | b'^' | b'&' | b'|',
                b'=',
                ..,
            ] => (F::Compound, 2, Operand),
            [b'&', b'&', ..] | [b'|', b'|', ..] => (F::Logical, 2, Operand),
            [b'*', b'*', ..] => (F::Arithmetic, 2, Operand),
            [b'<', b'<', ..] | [b'>', b'>', ..] => (F::Compound, 2, Operand),
            [b'=', ..] => (F::Assign, 1, Operand),
            [b'<' | b'>' | b'?', ..] => (F::Compare, 1, Operand),
            [b'!' | b'^', ..] => (F::Logical, 1, Operand),
            [b'+' | b'-' | b'*' | b'/' | b'%' | b'&', ..] => (F::Arithmetic, 1, Operand),
            [b'|' | b'~', ..] => (F::Other, 1, Operand),
            _ => {
                self.at = ascii::next_char(self.source, self.at);
                return Operand;
            }
        };
        self.take(part, self.at + width);
        next
    }
}

fn identifier_start(source: &str, at: usize) -> bool {
    match source.as_bytes().get(at) {
        Some(b'a'..=b'z' | b'A'..=b'Z' | b'_') => true,
        Some(128..) => source[at..].starts_with(unicode_ident::is_xid_start),
        _ => false,
    }
}

fn keyword(word: &str) -> Option<F> {
    Some(match word {
        "if" | "unless" | "else" | "elsif" | "then" | "case" | "when" => F::Conditional,
        "for" | "until" | "while" | "redo" => F::Repeat,
        "return" | "break" | "retry" | "next" | "yield" => F::Jump,
        "begin" | "rescue" | "ensure" => F::Exception,
        "raise" | "throw" | "fail" | "catch" => F::Raise,
        "do" => F::Do,
        "end" | "BEGIN" | "END" => F::End,
        "class" => F::Class,
        "module" => F::Module,
        "alias" | "undef" => F::Alias,
        "def" => F::Declare,
        "or" | "and" | "not" | "in" => F::LogicalWord,
        "defined?" => F::Defined,
        "self" => F::SelfRef,
        "super" => F::Super,
        "nil" => F::Nil,
        "true" | "false" => F::Boolean,
        "__FILE__" | "__LINE__" | "__ENCODING__" => F::BuiltinConstant,
        "require" | "require_relative" | "load" => F::Import,
        "include" | "extend" | "prepend" | "refine" | "using" => F::Include,
        "private" | "public" | "protected" => F::Visibility,
        "initialize"
        | "new"
        | "loop"
        | "attr_reader"
        | "attr_writer"
        | "attr_accessor"
        | "attr"
        | "private_class_method"
        | "public_class_method"
        | "module_function" => F::SpecialMethod,
        "p" | "puts" | "print" | "printf" | "sprintf" | "warn" | "lambda" | "exit" | "abort"
        | "gets" | "format" | "proc" | "sleep" | "rand" | "readline" => F::Kernel,
        _ => return None,
    })
}
