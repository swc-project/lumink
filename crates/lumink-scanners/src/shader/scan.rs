//! Scan both dialects in source order. A directive temporarily takes
//! over word classification without disturbing the interrupted declaration.

use super::{Part, Role, Shader, Use, Word, words};
use crate::{ascii, code, projection::Sink};
use memchr::{memchr, memchr2, memchr3};

#[derive(Clone, Copy, Default, PartialEq)]
enum Expect {
    #[default]
    Operand,
    Operator,
    TypeName,
    Declarator,
    AfterDeclarator,
    Member,
    Semantic,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Directive {
    #[default]
    None,
    Include,
    Define,
    Parameters,
    Expression,
    Extension,
    Replacement,
}

struct Scanner<'s, 'out, S> {
    source: &'s str,
    bytes: &'s [u8],
    at: usize,
    lang: Shader,
    sink: &'out mut S,
    expect: Expect,
    directive: Directive,
    line_start: Option<usize>,
    record: bool,
    fields: usize,
    generic: usize,
    conditional: usize,
}

pub(super) fn scan<'s>(lang: Shader, source: &'s str, sink: &mut impl Sink<Part<'s>>) {
    let at = usize::from(source.starts_with('\u{feff}')) * '\u{feff}'.len_utf8();
    let mut scanner = Scanner {
        source,
        bytes: source.as_bytes(),
        at,
        lang,
        sink,
        expect: Expect::Operand,
        directive: Directive::None,
        line_start: Some(at),
        record: false,
        fields: 0,
        generic: 0,
        conditional: 0,
    };
    while scanner.at < source.len() {
        let before = scanner.at;
        scanner.next();
        debug_assert!(scanner.at > before);
    }
}

impl<'s, S: Sink<Part<'s>>> Scanner<'s, '_, S> {
    fn byte(&self, at: usize) -> u8 {
        self.bytes.get(at).copied().unwrap_or_default()
    }

    fn token(&mut self, role: Role<'s>, start: usize, end: usize) {
        self.sink.token(
            Part {
                role,
                replacement: self.directive == Directive::Replacement,
            },
            start..end,
        );
    }

    fn next(&mut self) {
        let at = self.at;
        let ch = self.bytes[at];
        let next = self.byte(at + 1);
        match ch {
            b' ' | b'\t' => self.at += ascii::skip_spaces(&self.bytes[at..]),
            b'\x0c' | b'\x0b' => self.at += 1,
            b'\n' | b'\r' => {
                self.at = self.after_break(at);
                self.line_start = Some(self.at);
                self.directive = Directive::None;
            }
            b'\\' if matches!(next, b'\r' | b'\n') => {
                self.at = self.after_break(at + 1);
            }
            b'/' if matches!(next, b'/' | b'*') => self.comment(next == b'*'),
            b'#' if self.line_start.is_some() => self.directive(),
            _ => {
                self.line_start = None;
                match ch {
                    b'<' if self.directive == Directive::Include => self.system_path(),
                    b'"' | b'\'' => self.quoted(),
                    b'0'..=b'9' => self.number(at),
                    b'.' if next.is_ascii_digit() => self.number(at),
                    b'+' | b'-'
                        if self.expect == Expect::Operand
                            && self.directive == Directive::None
                            && (next.is_ascii_digit()
                                || next == b'.' && self.byte(at + 2).is_ascii_digit()) =>
                    {
                        self.number(at + 1)
                    }
                    b'a'..=b'z' | b'A'..=b'Z' | b'_' => self.word(),
                    _ if !ch.is_ascii()
                        && self.source[at..].starts_with(unicode_ident::is_xid_start) =>
                    {
                        self.word()
                    }
                    _ => self.symbol(),
                }
            }
        }
    }

    fn after_break(&self, at: usize) -> usize {
        at + 1 + usize::from(self.byte(at) == b'\r' && self.byte(at + 1) == b'\n')
    }

    fn comment(&mut self, block: bool) {
        let start = self.at;
        if block {
            let end = code::block_comment_end(self.bytes, start, false);
            self.token(Role::BlockComment, start, end);
            self.token(Role::BlockBegin, start, start + 2);
            if end >= start + 4 && self.bytes[end - 2..end] == *b"*/" {
                self.token(Role::BlockEnd, end - 2, end);
            }
            if memchr2(b'\r', b'\n', &self.bytes[start..end]).is_some() {
                self.directive = Directive::None;
                self.line_start = Some(end);
            } else if self.line_start.is_some() {
                self.line_start = Some(end);
            }
            self.at = end;
        } else {
            let mut end = start + 2;
            loop {
                end += ascii::line_end(&self.bytes[end..]);
                if end == self.bytes.len() || self.bytes[end - 1] != b'\\' {
                    break;
                }
                end = self.after_break(end);
            }
            self.token(Role::LineComment, start, end);
            self.token(Role::LineMarker, start, start + 2);
            self.at = end;
        }
    }

    fn directive(&mut self) {
        let at = self.at;
        let start = at + 1 + ascii::skip_spaces(&self.bytes[at + 1..]);
        let end = start + ascii::word_len(&self.bytes[start..]);
        let indent = self.line_start.take().unwrap();
        // TextMate includes indentation, while Zed starts at the hash.
        self.token(Role::DirectiveLine, indent, end);
        self.token(Role::Directive, at, end);
        self.directive = match &self.source[start..end] {
            "define" => Directive::Define,
            "include" => Directive::Include,
            "extension" if self.lang == Shader::Glsl => Directive::Extension,
            "if" | "ifdef" | "ifndef" | "elif" | "undef" => Directive::Expression,
            _ => Directive::Replacement,
        };
        self.at = end;
    }

    fn system_path(&mut self) {
        let start = self.at;
        let end = start + ascii::line_end(&self.bytes[start..]);
        self.at = memchr(b'>', &self.bytes[start..end]).map_or(end, |offset| start + offset + 1);
        self.token(Role::SystemPath, start, self.at);
        self.directive = Directive::Replacement;
    }

    fn quoted(&mut self) {
        let start = self.at;
        let end = code::quoted_end(self.source, start);
        let string = self.bytes[start] == b'"';
        self.token(
            if string {
                Role::String
            } else {
                Role::Character
            },
            start,
            end,
        );
        let mut at = start + 1;
        while let Some(offset) = memchr(b'\\', &self.bytes[at..end]) {
            let escape = at + offset;
            at = code::escaped_end(self.source, escape).min(end);
            if at > escape + 1 {
                self.token(Role::Escape, escape, at);
            }
        }
        self.at = end;
        if self.directive == Directive::None {
            self.expect = Expect::Operator;
        }
    }

    fn number(&mut self, digits: usize) {
        let start = self.at;
        let hex = matches!(self.bytes.get(digits..digits + 2), Some(b"0x" | b"0X"));
        let mut end = code::number_end(self.bytes, digits, true);
        if !hex
            && self.byte(end) == b'.'
            && self.byte(end + 1) != b'.'
            && !self.bytes[digits..end].contains(&b'.')
        {
            end += 1;
        }
        // Include the full suffix even where an editor splits the literal.
        // GLSL §4.1.4 uses lf for double, HLSL lex.literal.float uses h for half.
        let suffix = &self.bytes[end..];
        let size = match suffix {
            [b'l', b'f', ..] | [b'L', b'F', ..] if !hex && self.lang == Shader::Glsl => 2,
            [b'u' | b'U', b'l' | b'L', ..] | [b'l' | b'L', b'u' | b'U', ..] => 2,
            [b'u' | b'U' | b'l' | b'L' | b'f' | b'F', ..] => 1,
            [b'h' | b'H', ..] if self.lang == Shader::Hlsl => 1,
            _ => 0,
        };
        let after = self.byte(end + size);
        if !after.is_ascii_alphanumeric() && after != b'_' {
            end += size;
        }
        // The parser includes a unary sign in the literal; TextMate
        // assigns it a separate operator scope.
        self.token(Role::Number, start, end);
        if digits > start {
            self.token(Role::Sign, start, digits);
        }
        self.token(Role::Magnitude { hex }, digits, end);
        self.at = end;
        if self.directive == Directive::None {
            self.expect = Expect::Operator;
        }
    }

    fn word(&mut self) {
        let start = self.at;
        let end = code::ident_end(self.source, start, b"");
        let text = &self.source[start..end];
        let mut after = end;
        while self.byte(after).is_ascii_whitespace() {
            after += 1;
        }
        let next = self.byte(after);
        if self.directive == Directive::Expression && text == "defined" {
            self.token(Role::Defined, start, end);
            self.at = end;
            return;
        }
        let word = words::classify(self.lang, text);
        let member = self.expect == Expect::Member && self.directive == Directive::None;
        let usage = match self.directive {
            Directive::None => self.usage(word, text, after),
            Directive::Define if self.byte(end) == b'(' => Use::MacroFunction,
            Directive::Replacement if next == b'(' => Use::Function,
            Directive::Replacement => Use::Plain,
            _ => Use::PreprocessorName,
        };
        if usage == Use::Function && member {
            self.token(Role::Property, start, end);
        } else if matches!(usage, Use::Function | Use::Semantic)
            || usage == Use::MacroFunction && self.lang == Shader::Glsl
            || usage == Use::Plain && word == Word::Builtin
        {
            self.token(Role::Identifier, start, end);
        }
        self.token(Role::Word(text, word, usage), start, end);
        if self.lang == Shader::Glsl
            && !member
            && matches!(
                usage,
                Use::Plain | Use::Function | Use::MacroFunction | Use::PreprocessorName
            )
            && text.as_bytes()[0].is_ascii_uppercase()
            && text
                .bytes()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
        {
            self.token(Role::Constant, start, end);
        }
        match self.directive {
            Directive::Define if usage == Use::MacroFunction => {
                self.directive = Directive::Parameters
            }
            Directive::Define | Directive::Extension => self.directive = Directive::Replacement,
            _ => {}
        }
        self.at = end;
    }

    fn usage(&mut self, word: Word, text: &str, after: usize) -> Use {
        let next = self.byte(after);
        let prev = self.expect;
        self.expect = Expect::Operator;
        if prev == Expect::Semantic && !matches!(text, "register" | "packoffset") {
            return Use::Semantic;
        }
        if prev == Expect::TypeName {
            self.expect = Expect::Declarator;
            self.record = next == b'{';
            return Use::TypeName;
        }
        if prev == Expect::Member {
            return if next == b'(' {
                Use::Function
            } else {
                Use::Member
            };
        }
        match word {
            Word::Structure => {
                self.expect = Expect::TypeName;
                self.record = true;
            }
            Word::Keyword
            | Word::Flow
            | Word::Qualifier
            | Word::Precision
            | Word::Extension
            | Word::Subroutine => {
                self.expect = Expect::Operand;
            }
            Word::Name | Word::Type(_) | Word::Builtin if next == b'(' => {
                // Only definitions receive the extra HLSL function capture.
                // Stop at another opening parenthesis so malformed nested
                // declarations cannot repeatedly look ahead over the same text.
                if prev == Expect::Declarator && self.lang == Shader::Hlsl {
                    let args = &self.bytes[after + 1..];
                    if memchr3(b'(', b'{', b';', args).is_some_and(|i| args[i] == b';') {
                        return Use::Prototype;
                    }
                }
                return Use::Function;
            }
            Word::Type(_) | Word::Buffer => self.expect = Expect::Declarator,
            Word::Name | Word::Builtin if prev == Expect::Declarator => {
                self.expect = Expect::AfterDeclarator;
                if self.fields != 0 {
                    return Use::Field;
                }
            }
            Word::Name if self.lang == Shader::Glsl && next == b'{' => self.record = true,
            Word::Name if next.is_ascii_alphabetic() || next == b'_' || self.generic != 0 => {
                self.expect = Expect::Declarator;
                return Use::TypeName;
            }
            _ => {}
        }
        Use::Plain
    }

    fn symbol(&mut self) {
        let at = self.at;
        let size = match &self.bytes[at..] {
            [b'<', b'<', b'=', ..] | [b'>', b'>', b'=', ..] => 3,
            [
                b'+' | b'-' | b'!' | b'=' | b'*' | b'/' | b'%' | b'^' | b'&' | b'|' | b'<' | b'>',
                b'=',
                ..,
            ]
            | [b'-', b'>', ..]
            | [b':', b':', ..] => 2,
            [a @ (b'+' | b'-' | b'&' | b'|' | b'^' | b'<' | b'>'), b, ..] if a == b => 2,
            _ => ascii::next_char(self.source, at) - at,
        };
        self.at += size;
        let symbol = &self.source[at..self.at];
        self.token(Role::Symbol(symbol), at, self.at);
        if self.directive != Directive::None {
            if self.directive == Directive::Parameters && symbol == ")" {
                self.directive = Directive::Replacement;
            }
            return;
        }
        let prev = self.expect;
        self.expect = match symbol {
            "." | "->" => Expect::Member,
            "{" | "}" | ";" => {
                if symbol == "{" && (self.record || self.fields > 0) {
                    self.fields += 1;
                } else if symbol == "}" {
                    self.fields = self.fields.saturating_sub(1);
                }
                self.record = false;
                self.generic = 0;
                self.conditional = 0;
                Expect::Operand
            }
            "<" if self.lang == Shader::Hlsl && prev == Expect::Declarator => {
                self.generic += 1;
                Expect::Operand
            }
            ">" | ">>" if self.generic > 0 => {
                self.generic = self.generic.saturating_sub(symbol.len());
                Expect::Declarator
            }
            "?" => {
                self.conditional += 1;
                Expect::Operand
            }
            ":" if self.conditional > 0 => {
                self.conditional -= 1;
                Expect::Operand
            }
            ":" if self.lang == Shader::Hlsl && prev == Expect::AfterDeclarator => Expect::Semantic,
            ")" | "]" => Expect::AfterDeclarator,
            "++" | "--" => Expect::Operator,
            "," if self.fields > 0 => Expect::Declarator,
            _ => Expect::Operand,
        };
    }
}
