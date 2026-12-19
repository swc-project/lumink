//! Recognize assignments, strings, escapes and variable references for both projections.

use memchr::memchr2;
use std::ops::Range;
use swc_next_simd::memchr::AsciiByteSet;

use super::{Config, Part, Quote, Span};
use crate::ascii;

/// Emit parts in source order, parents before children. Overlapping parts
/// must nest even on incomplete lines so projections can skip parts and
/// forward the rest without sorting.
pub(super) fn document(config: Config, source: Span<'_>, emit: impl FnMut(Part, Range<usize>)) {
    let mut scanner = Scanner { config, emit };
    for line in source.lines() {
        scanner.line(line.skip_spaces());
    }
}

struct Scanner<F> {
    config: Config,
    emit: F,
}

impl<F: FnMut(Part, Range<usize>)> Scanner<F> {
    fn token(&mut self, part: Part, span: Span<'_>) {
        if !span.text.is_empty() {
            (self.emit)(part, span.range());
        }
    }

    fn is_comment(&self, byte: u8) -> bool {
        byte == b'#' || (self.config == Config::Ini && byte == b';')
    }

    fn comment(&mut self, span: Span<'_>) {
        self.token(Part::Comment(span.text.as_bytes()[0]), span);
        self.token(Part::CommentMarker, span.split(1).0);
    }

    fn line(&mut self, line: Span<'_>) {
        let Some(&first) = line.text.as_bytes().first() else {
            return;
        };
        if self.is_comment(first) {
            self.comment(line);
            return;
        }
        if self.config == Config::Ini && first == b'[' {
            self.section(line);
            return;
        }

        let (export, head) = if self.config == Config::Dotenv
            && (line.text.starts_with("export ") || line.text.starts_with("export\t"))
        {
            let (keyword, rest) = line.split(6);
            (Some(keyword), rest.skip_spaces())
        } else {
            (None, line)
        };
        let (key, rest) = split_key(head);
        let rest = rest.skip_spaces();
        if key.text.is_empty() || !rest.text.starts_with('=') {
            return;
        }
        let (equals, value) = rest.split(1);
        if let Some(keyword) = export {
            self.token(Part::Export, keyword);
        }
        self.token(Part::Key, key);
        self.token(Part::Equals, equals);
        self.value(value.skip_spaces());
    }

    fn section(&mut self, line: Span<'_>) {
        let Some(close) = line.text.find(']') else {
            return;
        };
        let (section, tail) = line.split(close + 1);
        self.token(Part::Section, section);
        let (open, body) = section.split(1);
        let (name, close) = body.split(close - 1);
        self.token(Part::Bracket, open);
        self.token(Part::SectionName, name);
        self.token(Part::Bracket, close);
        let tail = tail.skip_spaces();
        if tail
            .text
            .as_bytes()
            .first()
            .is_some_and(|&b| self.is_comment(b))
        {
            self.comment(tail);
        }
    }

    fn value(&mut self, mut input: Span<'_>) {
        const DOTENV: AsciiByteSet = AsciiByteSet::new(b"\\'\"#");
        const INI: AsciiByteSet = DOTENV.with_bytes(b";");
        let stops = match self.config {
            Config::Ini => &INI,
            Config::Dotenv => &DOTENV,
        };
        while let Some(&first) = input.text.as_bytes().first() {
            if self.is_comment(first) {
                self.comment(input);
                return;
            }
            if matches!(first, b'\'' | b'"') {
                input = self.quoted(input, first).skip_spaces();
                continue;
            }
            let (bare, rest) = input.split_unescaped(|bytes| stops.find(bytes));
            let bare = bare.trim_end_spaces();
            let part = if decimal(bare.text) {
                Part::Number
            } else if bare.text.eq_ignore_ascii_case("true")
                || bare.text.eq_ignore_ascii_case("false")
            {
                Part::Boolean
            } else {
                Part::Bare
            };
            self.token(part, bare);
            if self.config == Config::Dotenv {
                self.details(bare);
            }
            input = rest;
        }
    }

    fn quoted<'a>(&mut self, input: Span<'a>, delimiter: u8) -> Span<'a> {
        let single = delimiter == b'\'';
        let quote = if single { Quote::Single } else { Quote::Double };
        let literal = single && self.config == Config::Dotenv;
        let (open, rest) = input.split(1);
        let (body, tail) = if literal {
            rest.split(rest.text.find('\'').unwrap_or(rest.text.len()))
        } else {
            rest.split_unescaped(|bytes| memchr2(delimiter, b'\\', bytes))
        };
        let (close, next) = tail.split(usize::from(!tail.text.is_empty()));
        self.token(Part::String(quote), input.before(next));
        self.token(Part::OpenQuote, open);
        if !literal {
            self.details(body);
        }
        self.token(Part::CloseQuote, close);
        next
    }

    fn details(&mut self, mut input: Span<'_>) {
        while let Some(at) = memchr2(b'\\', b'$', input.text.as_bytes()) {
            let candidate = input.split(at).1;
            let (marker, tail) = candidate.split(1);
            if marker.text == "\\" {
                if tail.text.is_empty() {
                    break;
                };
                let (escape, next) = candidate.split(ascii::next_char(candidate.text, 1));
                self.token(Part::Escape, escape);
                input = next;
            } else if self.config == Config::Dotenv {
                input = self.variable(candidate);
            } else {
                input = tail;
            }
        }
    }

    // A failed candidate consumes its '$'. A later reference on the same line
    // remains visible even if the first one is missing its closing brace.
    fn variable<'a>(&mut self, input: Span<'a>) -> Span<'a> {
        let braced = input.text.starts_with("${");
        let (open, rest) = input.split(1 + usize::from(braced));
        if !matches!(
            rest.text.as_bytes().first(),
            Some(b'a'..=b'z' | b'A'..=b'Z' | b'_')
        ) {
            return rest;
        }
        let (name, tail) = rest.split_ascii_word();
        if braced && !tail.text.starts_with('}') {
            return tail;
        }
        let (close, next) = tail.split(usize::from(braced));
        self.token(Part::Interpolation, input.before(next));
        self.token(Part::OpenVariable, open);
        self.token(Part::Variable, name);
        self.token(Part::CloseVariable, close);
        next
    }
}

fn split_key(input: Span<'_>) -> (Span<'_>, Span<'_>) {
    let (word, rest) = input.split_ascii_word();
    if !matches!(rest.text.as_bytes().first(), Some(b'-' | b'.' | 128..)) {
        return (word, rest);
    }
    // Keys also allow dots, dashes and Unicode letters and numbers.
    let end = rest
        .text
        .find(|c: char| !c.is_alphanumeric() && !matches!(c, '_' | '-' | '.'))
        .unwrap_or(rest.text.len());
    input.split(word.text.len() + end)
}

fn decimal(text: &str) -> bool {
    let mut bytes = text.as_bytes();
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        bytes = &bytes[1..];
    }
    let mut digits = false;
    let mut dot = false;
    for &byte in bytes {
        match byte {
            b'0'..=b'9' => digits = true,
            b'.' if digits && !dot => {
                dot = true;
                digits = false;
            }
            _ => return false,
        }
    }
    digits
}
