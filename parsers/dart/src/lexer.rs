// Portions copyright (c) 2012, the Dart project authors. All rights reserved.
// Adapted under the BSD-style license in licenses/LICENSE-DART-BSD-3-Clause.txt.
// See THIRD_PARTY_NOTICES.md for attribution and adaptations.

//! Scan once. Group links let the parser skip a potential type or a
//! parameter list without consuming it or looking through its children.

use std::collections::HashMap;

use swc_next_simd::prelude::{SimdPartialEq, u8x16};

use crate::{Comment, CommentKind, Span};

mod identifier;
mod kind;
use identifier::IdentifierBlock;
pub use kind::Kind;

#[derive(Clone, Copy, Debug)]
pub(super) struct Token {
    pub start: u32,
    pub kind: Kind,
    // Zero is either a synthetic error or a width stored in the side table.
    pub len: u8,
    // Forward distance in tokens. Zero means unpaired.
    distance: u16,
}

const _: () = assert!(size_of::<Token>() == 8);

// Only openers carry a link, and their spelling is at most two bytes.
// A source offset can therefore identify either a long token's end byte
// or a distant closing token's index, never both. Keep the common case
// allocation-free even for large files with short individual groups.
#[derive(Default)]
pub(super) struct Overflow(Option<HashMap<u32, u32>>);

impl Overflow {
    #[cold]
    fn insert(&mut self, start: u32, value: u32) {
        self.0.get_or_insert_default().insert(start, value);
    }

    #[cold]
    fn get(&self, start: u32) -> u32 {
        self.0.as_ref().expect("missing extended token")[&start]
    }
}

impl Token {
    #[inline]
    pub(super) fn span(self, overflow: &Overflow) -> Span {
        let end = if self.len == 0 && self.kind != Kind::Error {
            overflow.get(self.start)
        } else {
            self.start + u32::from(self.len)
        };
        (self.start..end).into()
    }

    #[inline]
    pub(super) fn close(self, index: usize, overflow: &Overflow) -> Option<usize> {
        match self.distance {
            0 => None,
            u16::MAX => Some(overflow.get(self.start) as usize),
            distance => Some(index + usize::from(distance)),
        }
    }
}

#[derive(Default)]
pub(super) struct Tokens {
    pub items: Vec<Token>,
    pub overflow: Overflow,
    pub comments: Vec<Comment>,
    // Empty for balanced input. Only control blocks, collection initializers
    // and physical right braces take part in indentation-based recovery.
    pub recovery_indents: Vec<u32>,
}

#[derive(Clone, Copy)]
struct StringMode {
    quote: u8,
    triple: bool,
    raw: bool,
}

struct Scanner<'a> {
    source: &'a str,
    bytes: &'a [u8],
    pos: usize,
    identifiers: IdentifierBlock,
    tokens: Tokens,
    groups: Vec<(u32, Kind)>,
    // An interpolation may contain braces and nested interpolated strings.
    strings: Vec<(StringMode, usize)>,
    braces: usize,
    // Presence counts avoid searching the whole stack on stray closers.
    parens: usize,
    squares: usize,
}

pub(super) fn scan(source: &str) -> Tokens {
    let bytes = source.as_bytes();
    let mut scanner = Scanner {
        source,
        bytes,
        pos: if source.starts_with('\u{feff}') { 3 } else { 0 },
        identifiers: IdentifierBlock::default(),
        tokens: Tokens::default(),
        groups: Vec::new(),
        strings: Vec::new(),
        braces: 0,
        parens: 0,
        squares: 0,
    };
    // Short snippets tend to be dense. Bound spare capacity for larger files.
    let capacity = (source.len() / 3).min(source.len() / 5 + 512);
    scanner.tokens.items.reserve(capacity);
    if source[scanner.pos..].starts_with("#!") {
        scanner.comment(CommentKind::ScriptTag);
    }
    'tokens: while scanner.pos < bytes.len() {
        // Carry the first non-whitespace byte straight into classification.
        let mut start = scanner.pos;
        let mut byte = bytes[start];
        if byte.is_ascii_whitespace() {
            loop {
                start += 1;
                let Some(&next) = bytes.get(start) else {
                    break 'tokens;
                };
                if !next.is_ascii_whitespace() {
                    byte = next;
                    break;
                }
            }
            scanner.pos = start;
        }
        let kind = Kind::start(byte);
        if kind == Kind::Identifier {
            // Only a lowercase r needs a second byte to rule out a raw string.
            if byte == b'r' && matches!(bytes.get(start + 1), Some(b'\'' | b'"')) {
                scanner.string(true);
            } else {
                scanner.identifier(bytes, start);
            }
        } else {
            scanner.non_identifier(kind, byte);
        }
    }
    if scanner.braces != 0 {
        scanner.tokens.recovery_indents = scanner.recovery_indents();
    }
    scanner.tokens
}

const fn is_letter(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'$')
}

const IDENTIFIER_PART: [bool; 256] = {
    let mut table = [false; 256];
    let mut i = 0;
    while i < table.len() {
        let byte = i as u8;
        table[i] = is_letter(byte) || byte.is_ascii_digit();
        i += 1;
    }
    table
};

impl Scanner<'_> {
    // Adapted from AbstractScanner.getOffsetForCurlyBracketRecoveryStart.
    // A malformed expression can change which '}' the parser encounters.
    // Record indentation here and compare at the actual end of each block.
    #[cold]
    fn recovery_indents(&self) -> Vec<u32> {
        let items = &self.tokens.items;
        let Some(&(outer, _)) = self.groups.iter().find(|&&(_, k)| k == Kind::LBrace) else {
            return Vec::new();
        };
        let mut indents = vec![0; items.len()];
        let mut previous = items[outer as usize].start as usize;
        let mut indent = 0;
        for (i, token) in items.iter().enumerate().skip(outer as usize + 1) {
            let start = token.start as usize;
            let newline = memchr::memrchr2(b'\n', b'\r', &self.bytes[previous..start]);
            if let Some(offset) = newline {
                indent = (start - previous - offset - 1) as u32;
            }
            previous = start;

            // For a multiline condition use the keyword's indentation.
            let open = match token.kind {
                Kind::RBrace => {
                    // A closer in the middle of a line cannot signal an outdent.
                    indents[i] = if newline.is_some() { indent } else { u32::MAX };
                    continue;
                }
                Kind::If | Kind::While | Kind::For | Kind::Switch | Kind::Catch => {
                    let Some(params) = items.get(i + 1) else {
                        continue;
                    };
                    if params.kind != Kind::LParen {
                        continue;
                    }
                    let Some(close) = params.close(i + 1, &self.tokens.overflow) else {
                        continue;
                    };
                    close + 1
                }
                Kind::Else | Kind::Try | Kind::Finally => i + 1,
                Kind::Eq if items.get(i + 1).is_some_and(|t| t.kind == Kind::Const) => i + 2,
                Kind::Eq => i + 1,
                _ => continue,
            };
            if items.get(open).is_some_and(|t| t.kind == Kind::LBrace) {
                indents[open] = indent;
            }
        }
        indents
    }

    fn peek(&self, n: usize) -> u8 {
        self.bytes.get(self.pos + n).copied().unwrap_or(0)
    }

    // At punctuation sites the width is a constant, so the overflow
    // check disappears when inlined.
    #[inline(always)]
    fn push(&mut self, kind: Kind, start: usize) {
        debug_assert!(start < self.pos || kind == Kind::Error);
        let len = u8::try_from(self.pos - start).unwrap_or_else(|_| {
            self.tokens.overflow.insert(start as u32, self.pos as u32);
            0
        });
        self.tokens.items.push(Token {
            start: start as u32,
            kind,
            len,
            distance: 0,
        });
    }

    #[inline(always)]
    fn identifier(&mut self, bytes: &[u8], start: usize) {
        let tail = &bytes[start..];
        self.pos = self.identifiers.end(bytes, start + 1);
        self.push(Kind::word(tail, self.pos - start), start);
    }

    #[inline]
    fn non_identifier(&mut self, kind: Kind, byte: u8) {
        let start = self.pos;
        let next = self.peek(1);
        match kind {
            Kind::OtherOperator if byte == b'/' && matches!(next, b'/' | b'*') => {
                self.comment(if next == b'*' {
                    CommentKind::Block
                } else {
                    CommentKind::Line
                });
            }
            Kind::String => self.string(false),
            Kind::RBrace
                if self
                    .strings
                    .last()
                    .is_some_and(|&(_, depth)| depth == self.braces) =>
            {
                self.close(Kind::InterpolationStart, Kind::InterpolationEnd, start);
                if let Some((mode, _)) = self.strings.pop() {
                    self.string_body(mode, self.pos);
                }
            }
            Kind::Number => self.number(),
            Kind::Dot if next.is_ascii_digit() => self.number(),
            Kind::LParen | Kind::LBracket | Kind::LBrace => {
                self.pos += 1;
                match kind {
                    Kind::LParen => self.parens += 1,
                    Kind::LBracket => self.squares += 1,
                    _ => self.braces += 1,
                }
                self.groups.push((self.tokens.items.len() as u32, kind));
                self.push(kind, start);
            }
            Kind::RParen => self.close(Kind::LParen, kind, start),
            Kind::RBracket => self.close(Kind::LBracket, kind, start),
            Kind::RBrace => self.close(Kind::LBrace, kind, start),
            Kind::Gt => self.close(Kind::Lt, kind, start),
            Kind::Semicolon | Kind::Colon | Kind::Hash => {
                self.discard_angles();
                self.pos += 1;
                self.push(kind, start);
            }
            Kind::Dot if next == b'.' => self.operator(kind, byte, next),
            Kind::Comma | Kind::At | Kind::Dot => {
                self.pos += 1;
                self.push(kind, start);
            }
            Kind::Error => {
                // Dart identifiers are ASCII. Retain unexpected Unicode scalars
                // whole so recovery never produces a partial UTF-8 span.
                self.pos += 1;
                while !self.source.is_char_boundary(self.pos) {
                    self.pos += 1;
                }
                self.push(Kind::Error, start);
            }
            _ => self.operator(kind, byte, next),
        }
    }

    #[inline]
    fn comment(&mut self, kind: CommentKind) {
        let start = self.pos;
        let kind = match kind {
            CommentKind::Block if self.peek(2) == b'*' => CommentKind::DocumentationBlock,
            CommentKind::Line if self.peek(2) == b'/' && self.peek(3) != b'/' => {
                CommentKind::DocumentationLine
            }
            _ => kind,
        };
        self.pos += 2;
        if kind.is_block() {
            let mut depth = 1;
            while depth > 0 && self.pos < self.bytes.len() {
                // Only these two bytes can begin a nesting transition.
                let tail = &self.bytes[self.pos..];
                let Some(offset) = memchr::memchr2(b'/', b'*', tail) else {
                    self.pos = self.bytes.len();
                    break;
                };
                self.pos += offset;
                match (self.peek(0), self.peek(1)) {
                    (b'/', b'*') => {
                        depth += 1;
                        self.pos += 2;
                    }
                    (b'*', b'/') => {
                        depth -= 1;
                        self.pos += 2;
                    }
                    _ => self.pos += 1,
                }
            }
            if depth > 0 {
                self.push(Kind::Error, self.pos);
            }
        } else {
            loop {
                let tail = &self.bytes[self.pos..];
                let Some(&block) = tail.first_chunk::<16>() else {
                    self.pos += memchr::memchr2(b'\r', b'\n', tail).unwrap_or(tail.len());
                    break;
                };
                let bytes = u8x16::from_array(block);
                let newline =
                    bytes.simd_eq(u8x16::splat(b'\r')) | bytes.simd_eq(u8x16::splat(b'\n'));
                if let Some(offset) = newline.first_set() {
                    self.pos += offset;
                    break;
                }
                self.pos += 16;
            }
        }
        self.tokens.comments.push(Comment {
            span: (start as u32..self.pos as u32).into(),
            kind,
        });
    }

    fn number(&mut self) {
        let start = self.pos;
        if self.peek(0) == b'0' && matches!(self.peek(1), b'x' | b'X') {
            self.pos += 2;
            while self.peek(0).is_ascii_hexdigit() || self.peek(0) == b'_' {
                self.pos += 1;
            }
        } else {
            self.digits();
            if self.peek(0) == b'.' && self.peek(1).is_ascii_digit() {
                self.pos += 1;
                self.digits();
            }
            if matches!(self.peek(0), b'e' | b'E') {
                let exponent = 1 + usize::from(matches!(self.peek(1), b'+' | b'-'));
                if self.peek(exponent).is_ascii_digit() {
                    self.pos += exponent;
                    self.digits();
                }
            }
        }
        self.push(Kind::Number, start);
    }

    fn digits(&mut self) {
        while self.peek(0).is_ascii_digit() || self.peek(0) == b'_' {
            self.pos += 1;
        }
    }

    fn string(&mut self, raw: bool) {
        let start = self.pos;
        self.pos += usize::from(raw);
        let quote = self.peek(0);
        let triple = self.peek(1) == quote && self.peek(2) == quote;
        self.pos += if triple { 3 } else { 1 };
        self.string_body(StringMode { quote, triple, raw }, start);
    }

    fn string_body(&mut self, mode: StringMode, mut start: usize) {
        while self.pos < self.bytes.len() {
            // These are the only bytes that can affect any string mode.
            // Resolve raw, triple and interpolation rules at the actual hit.
            if let Some(&block) = self.bytes[self.pos..].first_chunk::<16>() {
                let bytes = u8x16::from_array(block);
                let special = bytes.simd_eq(u8x16::splat(mode.quote))
                    | bytes.simd_eq(u8x16::splat(b'\\'))
                    | bytes.simd_eq(u8x16::splat(b'$'))
                    | bytes.simd_eq(u8x16::splat(b'\r'))
                    | bytes.simd_eq(u8x16::splat(b'\n'));
                let Some(offset) = special.first_set() else {
                    self.pos += 16;
                    continue;
                };
                self.pos += offset;
            }
            let byte = self.peek(0);
            let next = self.peek(1);
            if byte == mode.quote && (!mode.triple || (next == byte && self.peek(2) == byte)) {
                self.pos += if mode.triple { 3 } else { 1 };
                self.push(Kind::String, start);
                return;
            }
            if !mode.triple && matches!(byte, b'\n' | b'\r') {
                break;
            }
            if mode.raw || !matches!(byte, b'\\' | b'$') {
                self.pos += 1;
                continue;
            }
            if start != self.pos {
                self.push(Kind::String, start);
            }
            start = self.pos;
            self.pos += 1;
            if byte == b'\\' {
                self.escape(next);
                self.push(Kind::Escape, start);
            } else if self.interpolation(mode, start) {
                return;
            }
            start = self.pos;
        }
        if start != self.pos {
            self.push(Kind::String, start);
        }
        self.push(Kind::Error, self.pos);
    }

    // AbstractScanner.tokenizeStringInterpolation and
    // tokenizeInterpolatedIdentifier. A dollar can start an ordinary
    // identifier, but is not permitted inside an interpolated identifier.
    fn interpolation(&mut self, mode: StringMode, dollar: usize) -> bool {
        let next = self.peek(0);
        if next == b'{' {
            self.pos += 1;
            self.strings.push((mode, self.braces));
            self.groups
                .push((self.tokens.items.len() as u32, Kind::InterpolationStart));
            self.push(Kind::InterpolationStart, dollar);
            return true;
        }
        self.push(Kind::Dollar, dollar);
        let start = self.pos;
        if next.is_ascii_alphabetic() || next == b'_' {
            self.pos += 1;
            while self.peek(0).is_ascii_alphanumeric() || self.peek(0) == b'_' {
                self.pos += 1;
            }
            self.push(Kind::InterpolatedName, start);
        } else {
            self.push(Kind::Error, start);
        }
        false
    }

    fn escape(&mut self, next: u8) {
        if self.pos == self.bytes.len() || matches!(next, b'\r' | b'\n') {
            return;
        }
        self.pos += 1;
        while !self.source.is_char_boundary(self.pos) {
            self.pos += 1;
        }
        let braced = next == b'u' && self.peek(0) == b'{';
        let limit = match next {
            b'x' => 2,
            b'u' if braced => {
                self.pos += 1;
                6
            }
            b'u' => 4,
            _ => return,
        };
        for _ in 0..limit {
            if !self.peek(0).is_ascii_hexdigit() {
                break;
            }
            self.pos += 1;
        }
        if braced && self.peek(0) == b'}' {
            self.pos += 1;
        }
    }

    #[inline]
    fn operator(&mut self, single: Kind, a: u8, b: u8) {
        let start = self.pos;
        // All single-byte delimiters have already been handled.
        let (kind, len) = match (a, b) {
            (b'.', b'.') if self.peek(2) == b'.' => {
                (Kind::OtherOperator, 3 + usize::from(self.peek(3) == b'?'))
            }
            (b'.', b'.') => (Kind::Cascade, 2),
            (b'?', b'.') if self.peek(2) == b'.' => (Kind::NullCascade, 3),
            (b'?', b'.') => (Kind::NullDot, 2),
            (b'=', b'>') => (Kind::Arrow, 2),
            (b'=', b'=') => (Kind::EqEq, 2),
            (b'!', b'=') => (Kind::NotEq, 2),
            (b'&', b'&') => (Kind::And, 2),
            (b'|', b'|') => (Kind::Or, 2),
            (b'~', b'/') | (b'?', b'?') | (b'<', b'<') => {
                (Kind::OtherOperator, 2 + usize::from(self.peek(2) == b'='))
            }
            (b'+', b'+') | (b'-', b'-') => (Kind::OtherOperator, 2),
            (b'<' | b'+' | b'-' | b'*' | b'/' | b'%' | b'&' | b'|' | b'^', b'=') => {
                (Kind::OtherOperator, 2)
            }
            // The expression path rejoins runs of '>' only after resolving
            // the ambiguity between shifts and type arguments.
            _ => (single, 1),
        };
        self.pos += len;
        match kind {
            Kind::Lt => self.groups.push((self.tokens.items.len() as u32, kind)),
            Kind::Question => {}
            _ => self.discard_angles(),
        }
        self.push(kind, start);
    }

    // Operators and statement boundaries rule out type arguments at this
    // nesting level. A later comparison must not close an earlier '<'.
    #[inline]
    fn discard_angles(&mut self) {
        while self.groups.last().is_some_and(|&(_, k)| k == Kind::Lt) {
            self.groups.pop();
        }
    }

    #[inline(always)]
    fn close(&mut self, expected: Kind, kind: Kind, start: usize) {
        self.pos = start + 1;
        if let Some(&(index, k)) = self.groups.last()
            && k == expected
        {
            self.groups.pop();
            self.link(index);
            self.remove_open(expected);
        } else if expected != Kind::Lt {
            self.recover_close(expected);
        }
        self.push(kind, start);
    }

    #[inline(always)]
    fn link(&mut self, index: u32) {
        let end = self.tokens.items.len() as u32;
        let open = &mut self.tokens.items[index as usize];
        let distance = end - index;
        if distance >= u32::from(u16::MAX) {
            self.tokens.overflow.insert(open.start, end);
        }
        open.distance = distance.min(u32::from(u16::MAX)) as u16;
    }

    fn remove_open(&mut self, kind: Kind) {
        match kind {
            Kind::LParen => self.parens -= 1,
            Kind::LBracket => self.squares -= 1,
            Kind::LBrace => self.braces -= 1,
            _ => {}
        }
    }

    // AbstractScanner.discardBeginGroupUntil keeps the original stack
    // when the closer has no opener. Otherwise abandon unmatched inner
    // groups, ignoring tentative '<' groups. The parser reports missing
    // closers at the actual recovery point.
    #[cold]
    fn recover_close(&mut self, expected: Kind) {
        let found = match expected {
            Kind::LParen => self.parens > 0,
            Kind::LBracket => self.squares > 0,
            Kind::LBrace => self.braces > 0,
            _ => true,
        };
        if !found {
            return;
        }
        while let Some(&(i, kind)) = self.groups.last() {
            if kind != expected && matches!(kind, Kind::InterpolationStart | Kind::LBrace) {
                break;
            }
            self.groups.pop();
            self.remove_open(kind);
            if kind == expected {
                self.link(i);
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Kind, scan};

    #[test]
    fn dispatch_after_whitespace_distinguishes_raw_strings_from_words() {
        let source = "\u{feff}#!dart\r\n r\trName\x0crequired return r'$r' r\"\"\"$r\"\"\"  \n";
        let tokens = scan(source);
        let spellings = tokens
            .items
            .iter()
            .map(|t| (t.kind, crate::span_text(source, t.span(&tokens.overflow))))
            .collect::<Vec<_>>();
        assert_eq!(
            spellings,
            [
                (Kind::Identifier, "r"),
                (Kind::Identifier, "rName"),
                (Kind::Required, "required"),
                (Kind::Return, "return"),
                (Kind::String, "r'$r'"),
                (Kind::String, "r\"\"\"$r\"\"\""),
            ]
        );
        assert_eq!(scan(" \tr").items[0].kind, Kind::Identifier);
        assert!(scan(" \t\n").items.is_empty());
    }

    #[test]
    fn token_width_and_group_distance_limits() {
        for len in [254, 255, 256] {
            let tokens = scan(&"a".repeat(len));
            let span = tokens.items[0].span(&tokens.overflow);
            assert_eq!(span, (0..len as u32).into());
            assert_eq!(tokens.overflow.0.is_some(), len > 255);
        }
        for distance in [65_534, 65_535, 65_536] {
            let count = distance - 1;
            let last = if count % 2 == 1 { "0" } else { "" };
            let tokens = scan(&format!("[{}{last}]", "0,".repeat(count / 2)));
            assert_eq!(tokens.items[0].close(0, &tokens.overflow), Some(distance));
            assert_eq!(tokens.items[distance].kind, Kind::RBracket);
            assert_eq!(tokens.overflow.0.is_some(), distance >= 65_535);
        }
    }

    #[test]
    fn recovery_links_distant_delimiters_across_an_unclosed_list() {
        let tokens = scan(&format!("f([{})", "0,".repeat(32_768)));
        let end = tokens.items.len() - 1;
        assert_eq!(tokens.items[end].kind, Kind::RParen);
        assert_eq!(tokens.items[1].close(1, &tokens.overflow), Some(end));
        assert_eq!(tokens.items[2].close(2, &tokens.overflow), None);
    }
}
