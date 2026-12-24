use std::collections::HashMap;

use crate::{LuaVersion, Span};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TokenKind {
    Name,
    Number,
    String,
    LongString,
    Comment,
    LongComment,
    Shebang,
    Local,
    /// Only a declaration can turn this contextual name into a keyword.
    Global,
    Break,
    Do,
    Else,
    ElseIf,
    End,
    For,
    Function,
    Goto,
    If,
    In,
    Repeat,
    Return,
    Then,
    Until,
    While,
    And,
    Not,
    Or,
    Nil,
    True,
    False,
    Plus,
    Minus,
    Mul,
    Div,
    IDiv,
    Concat,
    Assign,
    Eq,
    Ge,
    Le,
    Ne,
    Shl,
    Shr,
    Lt,
    Gt,
    Mod,
    Pow,
    Len,
    BitAnd,
    BitOr,
    BitXor,
    LeftBracket,
    RightBracket,
    LeftParen,
    RightParen,
    LeftBrace,
    RightBrace,
    Semicolon,
    Colon,
    DbColon,
    Comma,
    Dot,
    Dots,
    // Extended LuaJIT. Contextual words are promoted by the parser.
    Const,
    Continue,
    CompoundAssign,
    ArithmeticShr,
    LogicalAnd,
    LogicalOr,
    Bang,
    NotEqual,
    Question,
    ConditionalColon,
    Coalesce,
    Safe,
    Arrow,
    Invalid,
    Eof,
}

use TokenKind as T;

#[derive(Clone, Copy)]
pub(super) struct Token {
    pub kind: T,
    pub span: Span,
    pub unfinished: bool,
}

/// Cursor positions are bytes. Delimiter scans can pass through a multibyte
/// scalar, but can only end at ASCII punctuation or EOF.
pub(super) struct Lexer<'a> {
    pub source: &'a str,
    bytes: &'a [u8],
    pos: usize,
    pub version: LuaVersion,
    last_closers: Option<HashMap<usize, usize>>,
}

impl<'a> Lexer<'a> {
    pub fn new(source: &'a str, version: LuaVersion) -> Self {
        Self {
            source,
            bytes: source.as_bytes(),
            pos: 0,
            version,
            last_closers: None,
        }
    }

    fn byte(&self) -> u8 {
        self.bytes.get(self.pos).copied().unwrap_or_default()
    }

    fn eat(&mut self, byte: u8) -> bool {
        if self.byte() != byte {
            return false;
        }
        self.pos += 1;
        true
    }

    fn line(&mut self) {
        let tail = &self.bytes[self.pos..];
        self.pos += memchr::memchr2(b'\r', b'\n', tail).unwrap_or(tail.len());
    }

    #[inline(always)]
    pub fn next(&mut self) -> Token {
        let mut start = self.pos;
        let mut unfinished = false;
        let kind = loop {
            let Some(&first) = self.bytes.get(start) else {
                self.pos = start;
                break T::Eof;
            };
            match START[first as usize] {
                None => start += 1,
                Some(T::Name) => break self.identifier(start),
                Some(T::Number) => {
                    // A single decimal digit needs no exponent or suffix scan.
                    self.pos = start + 1;
                    let jit = self.version == LuaVersion::LuaJit;
                    if matches!(
                        self.bytes.get(start + 1),
                        Some(b'0'..=b'9' | b'.' | b'e' | b'E' | b'x' | b'X')
                    ) || jit
                    {
                        break self.number(first, jit);
                    }
                    break T::Number;
                }
                Some(T::Assign) => {
                    self.pos = start + 1;
                    break if self.eat(b'=') { T::Eq } else { T::Assign };
                }
                Some(T::Dot) if !matches!(self.bytes.get(start + 1), Some(b'.' | b'0'..=b'9')) => {
                    self.pos = start + 1;
                    break T::Dot;
                }
                Some(T::Invalid | T::Dot) => {
                    self.pos = start + 1;
                    break self.scan(first, start, &mut unfinished);
                }
                Some(kind) => {
                    self.pos = start + 1;
                    break kind;
                }
            }
        };
        Token {
            kind,
            span: (start as u32..self.pos as u32).into(),
            unfinished,
        }
    }

    #[inline(never)]
    fn scan(&mut self, first: u8, start: usize, unfinished: &mut bool) -> T {
        let jit = self.version == LuaVersion::LuaJit;
        match first {
            b'#' if start == 0 => {
                self.line();
                T::Shebang
            }
            b'-' if self.eat(b'-') => {
                if self.eat(b'[') && self.long_bracket(unfinished) {
                    return T::LongComment;
                }
                *unfinished = false;
                self.line();
                T::Comment
            }
            b'[' => {
                if self.long_bracket(unfinished) {
                    T::LongString
                } else {
                    T::LeftBracket
                }
            }
            b'\'' | b'"' => {
                *unfinished = !self.quoted(first);
                T::String
            }
            128..=255 => {
                self.pos = start;
                self.unicode(start)
            }
            b'.' if self.byte().is_ascii_digit() => self.number(first, jit),
            b'.' if self.eat(b'.') => {
                if self.eat(b'.') {
                    T::Dots
                } else if jit && self.eat(b'=') {
                    T::CompoundAssign
                } else {
                    T::Concat
                }
            }
            b'.' => T::Dot,
            b'<' if self.eat(b'=') => T::Le,
            b'>' if self.eat(b'=') => T::Ge,
            b'<' if self.eat(b'<') => {
                if jit && self.eat(b'=') {
                    T::CompoundAssign
                } else {
                    T::Shl
                }
            }
            b'>' if self.eat(b'>') => {
                if jit && self.eat(b'=') {
                    T::CompoundAssign
                } else {
                    T::Shr
                }
            }
            b'<' => T::Lt,
            b'>' => T::Gt,
            b'~' if self.eat(b'=') => T::Ne,
            b'~' if jit && self.bytes[self.pos..].starts_with(b">>") => {
                self.pos += 2;
                if self.eat(b'=') {
                    T::CompoundAssign
                } else {
                    T::ArithmeticShr
                }
            }
            b'~' => T::BitXor,
            b'/' if self.eat(b'/') => T::IDiv,
            b'+' | b'-' | b'*' | b'/' | b'%' | b'^' | b'&' | b'|' if jit && self.eat(b'=') => {
                T::CompoundAssign
            }
            b'|' if jit && self.eat(b'|') => T::LogicalOr,
            b'&' if jit && self.eat(b'&') => T::LogicalAnd,
            b'-' if jit && self.eat(b'>') => T::Arrow,
            b'?' if jit && self.eat(b'.') => T::Safe,
            b'?' if jit && self.eat(b'?') => T::Coalesce,
            b'?' if jit => T::Question,
            b'!' if jit && self.eat(b'=') => T::NotEqual,
            b'!' if jit => T::Bang,
            b'+' => T::Plus,
            b'-' => T::Minus,
            b'*' => T::Mul,
            b'/' => T::Div,
            b'%' => T::Mod,
            b'^' => T::Pow,
            b'#' => T::Len,
            b'&' => T::BitAnd,
            b'|' => T::BitOr,
            b':' if self.eat(b':') => T::DbColon,
            b':' => T::Colon,
            _ => T::Invalid,
        }
    }

    #[inline(always)]
    fn identifier(&mut self, start: usize) -> T {
        let mut end = start + 1;
        while let Some(&byte) = self.bytes.get(end) {
            if !NAME_BYTE[byte as usize] {
                if !byte.is_ascii() {
                    self.pos = end;
                    return self.unicode(start);
                }
                break;
            }
            end += 1;
        }
        self.pos = end;
        self.keyword(start, end)
    }

    #[inline(always)]
    fn keyword(&self, start: usize, end: usize) -> T {
        let len = end - start;
        if !(2..=8).contains(&len) {
            return T::Name;
        }
        let name = &self.bytes[start..end];
        let (candidate, kind) = KEYWORDS[keyword_slot(name)];
        // Mask off the following token. Near EOF, pad the word without
        // reading beyond the slice. Identifiers never contain a zero byte.
        let bytes = if let Some(&chunk) = self.bytes[start..].first_chunk::<8>() {
            u64::from_le_bytes(chunk) & (u64::MAX >> ((8 - len) * 8))
        } else {
            keyword_bytes(name)
        };
        if candidate == bytes && (kind != T::Goto || self.version != LuaVersion::Lua51) {
            kind
        } else {
            T::Name
        }
    }

    #[inline(never)]
    fn unicode(&mut self, start: usize) -> T {
        let ascii_end = self.pos;
        for ch in self.source[self.pos..].chars() {
            if self.pos == start && !ch.is_alphabetic() {
                self.pos += ch.len_utf8();
                return T::Invalid;
            }
            if ch != '_' && !ch.is_alphanumeric() {
                break;
            }
            self.pos += ch.len_utf8();
        }
        // A non-identifier scalar after an ASCII word leaves that word
        // intact, including its possible keyword role (for example "if…").
        if self.pos == ascii_end {
            self.keyword(start, ascii_end)
        } else {
            T::Name
        }
    }

    #[inline(never)]
    fn number(&mut self, first: u8, jit: bool) -> T {
        if jit && first == b'0' {
            while self.eat(b'_') {}
        }
        let hex = first == b'0' && (self.eat(b'x') || self.eat(b'X'));
        let binary = jit && first == b'0' && !hex && (self.eat(b'b') || self.eat(b'B'));
        let mut fraction = first == b'.';
        let mut exponent = false;
        loop {
            let byte = self.byte();
            let digit = if binary {
                matches!(byte, b'0' | b'1')
            } else if hex && !exponent {
                byte.is_ascii_hexdigit()
            } else {
                byte.is_ascii_digit()
            };
            if digit || (jit && byte == b'_') {
                self.pos += 1;
            } else if binary || exponent {
                break;
            } else if !fraction && self.eat(b'.') {
                fraction = true;
            } else if byte.eq_ignore_ascii_case(if hex { &b'p' } else { &b'e' }) {
                exponent = true;
                self.pos += 1;
                if !self.eat(b'+') {
                    self.eat(b'-');
                }
            } else {
                break;
            }
        }
        if jit && !self.eat(b'i') && !self.eat(b'I') && !fraction && !exponent {
            while matches!(self.byte(), b'u' | b'U' | b'l' | b'L') {
                self.pos += 1;
            }
        }
        T::Number
    }

    #[inline(never)]
    fn quoted(&mut self, quote: u8) -> bool {
        while self.pos < self.bytes.len() {
            if self.eat(quote) {
                return true;
            }
            if matches!(self.byte(), b'\n' | b'\r') {
                break;
            }
            if !self.eat(b'\\') {
                self.pos += 1;
                continue;
            }
            if self.eat(b'z') {
                while space(self.byte()) {
                    self.pos += 1;
                }
            } else if self.eat(b'\r') {
                self.eat(b'\n');
            } else if self.eat(b'\n') {
                self.eat(b'\r');
            } else if self.pos < self.bytes.len() {
                self.pos += 1;
            }
        }
        false
    }

    // Called after the first '['. A mismatched closer can share its last
    // bracket with the next candidate, so consume only the run of equals.
    #[inline(never)]
    fn long_bracket(&mut self, unfinished: &mut bool) -> bool {
        let start = self.pos;
        while self.eat(b'=') {}
        let equals = self.pos - start;
        if !self.eat(b'[') {
            *unfinished = equals != 0;
            // No opening delimiter. Report the unfinished prefix on '['
            // and leave the equals signs for the next token.
            self.pos = start;
            return false;
        }
        let body = self.pos;
        if let Some(closers) = &self.last_closers
            && closers.get(&equals).is_none_or(|&last| last < body)
        {
            *unfinished = true;
            self.recover_long();
            return true;
        }
        while let Some(offset) = memchr::memchr(b']', &self.bytes[self.pos..]) {
            self.pos += offset + 1;
            let start = self.pos;
            while self.eat(b'=') {}
            if self.pos - start == equals && self.eat(b']') {
                return true;
            }
        }
        *unfinished = true;
        // Only after a failed scan, index the last closer of each width.
        // A file with thousands of unfinished openers must not repeatedly
        // scan to EOF. No index or speculative recovery on well-formed input.
        let mut closers = HashMap::new();
        for (at, &b) in self.bytes.iter().enumerate().skip(body) {
            if b == b']' {
                let suffix = &self.bytes[at + 1..];
                let width = suffix.iter().take_while(|&&b| b == b'=').count();
                if suffix.get(width) == Some(&b']') {
                    closers.insert(width, at);
                }
            }
        }
        self.last_closers = Some(closers);
        self.pos = body;
        self.recover_long();
        true
    }

    #[cold]
    fn recover_long(&mut self) {
        loop {
            self.line();
            let end = self.pos;
            while space(self.byte()) {
                self.pos += 1;
            }
            if self.pos == self.bytes.len() {
                return;
            }
            let line = &self.source[self.pos..];
            if resumes_statement(line) {
                self.pos = end;
                return;
            }
        }
    }
}

fn resumes_statement(line: &str) -> bool {
    let word = line
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .next()
        .unwrap();
    matches!(
        word,
        "local"
            | "function"
            | "for"
            | "if"
            | "return"
            | "while"
            | "repeat"
            | "do"
            | "end"
            | "else"
            | "elseif"
            | "until"
            | "goto"
            | "break"
    ) || (!word.is_empty()
        && line[word.len()..]
            .trim_start_matches([' ', '\t'])
            .starts_with(['(', '=', '.', ':', '[', '{', '\'', '"']))
}

// The table must separate all keywords, but other names can land in
// the same slots. Check the full spelling before accepting a keyword.
const fn keyword_slot(name: &[u8]) -> usize {
    (name.len() * 8 + name[0] as usize + name[name.len() - 1] as usize) & 63
}

const fn keyword_bytes(name: &[u8]) -> u64 {
    let mut bytes = [0; 8];
    bytes.split_at_mut(name.len()).0.copy_from_slice(name);
    u64::from_le_bytes(bytes)
}

const KEYWORDS: [(u64, T); 64] = {
    let mut table = [(0, T::Name); 64];
    macro_rules! keyword {
        ($word:literal, $kind:ident) => {{
            let slot = keyword_slot($word);
            assert!(table[slot].0 == 0);
            table[slot] = (keyword_bytes($word), T::$kind);
        }};
    }
    keyword!(b"and", And);
    keyword!(b"break", Break);
    keyword!(b"do", Do);
    keyword!(b"else", Else);
    keyword!(b"elseif", ElseIf);
    keyword!(b"end", End);
    keyword!(b"false", False);
    keyword!(b"for", For);
    keyword!(b"function", Function);
    keyword!(b"goto", Goto);
    keyword!(b"if", If);
    keyword!(b"in", In);
    keyword!(b"local", Local);
    keyword!(b"nil", Nil);
    keyword!(b"not", Not);
    keyword!(b"or", Or);
    keyword!(b"repeat", Repeat);
    keyword!(b"return", Return);
    keyword!(b"then", Then);
    keyword!(b"true", True);
    keyword!(b"until", Until);
    keyword!(b"while", While);
    table
};

// Keep the common case out of the delimiter, string and numeral scanners.
// None skips whitespace. Names, digits, dots and assignment prefixes have short
// continuations. Invalid delegates to the full scanner.
const START: [Option<T>; 256] = {
    let mut table = [Some(T::Invalid); 256];
    let mut i = 0;
    while i < 128 {
        table[i] = match i as u8 {
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => Some(T::Name),
            b'0'..=b'9' => Some(T::Number),
            b'=' => Some(T::Assign),
            b'.' => Some(T::Dot),
            b';' => Some(T::Semicolon),
            b',' => Some(T::Comma),
            b'(' => Some(T::LeftParen),
            b')' => Some(T::RightParen),
            b'{' => Some(T::LeftBrace),
            b'}' => Some(T::RightBrace),
            b']' => Some(T::RightBracket),
            b if space(b) => None,
            _ => Some(T::Invalid),
        };
        i += 1;
    }
    table
};

const NAME_BYTE: [bool; 256] = {
    let mut table = [false; 256];
    let mut i = 0;
    while i < 128 {
        table[i] = (i as u8).is_ascii_alphanumeric() || i == b'_' as usize;
        i += 1;
    }
    table
};

const fn space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n' | 11 | 12)
}
