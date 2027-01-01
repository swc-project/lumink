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
    match config {
        Config::Ini => Scanner::<_, false>::scan(source, emit),
        Config::Dotenv => Scanner::<_, true>::scan(source, emit),
    }
}

struct Scanner<'s, F, const DOTENV: bool> {
    emit: F,
    source: Span<'s>,
    resume: usize,
}

impl<'s, F: FnMut(Part, Range<usize>), const DOTENV: bool> Scanner<'s, F, DOTENV> {
    fn scan(source: Span<'s>, emit: F) {
        let mut scanner = Self {
            emit,
            source,
            resume: 0,
        };
        for line in source.lines() {
            if !DOTENV || line.range().start >= scanner.resume {
                scanner.line(line.skip_spaces());
            }
        }
    }

    fn token(&mut self, part: Part, span: Span<'_>) {
        if !span.text.is_empty() {
            (self.emit)(part, span.range());
        }
    }

    fn is_comment(byte: u8) -> bool {
        byte == b'#' || (!DOTENV && byte == b';')
    }

    fn comment(&mut self, span: Span<'_>) {
        self.token(Part::Comment(span.text.as_bytes()[0]), span);
        self.token(Part::CommentMarker, span.split(1).0);
    }

    fn line(&mut self, line: Span<'s>) {
        let Some(&first) = line.text.as_bytes().first() else {
            return;
        };
        if Self::is_comment(first) {
            self.comment(line);
            return;
        }
        if !DOTENV && first == b'[' {
            self.section(line);
            return;
        }

        let (export, head) =
            if DOTENV && (line.text.starts_with("export ") || line.text.starts_with("export\t")) {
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
            .is_some_and(|&b| Self::is_comment(b))
        {
            self.comment(tail);
        }
    }

    fn value(&mut self, mut input: Span<'s>) {
        const VALUE: AsciiByteSet = AsciiByteSet::new(b"\\'\"#");
        const INI: AsciiByteSet = VALUE.with_bytes(b";");
        let stops = if DOTENV { &VALUE } else { &INI };
        let start = input.range().start;
        while let Some(&first) = input.text.as_bytes().first() {
            if Self::is_comment(first) {
                self.comment(input);
                return;
            }
            if matches!(first, b'\'' | b'"') {
                let multiline = DOTENV && input.range().start == start;
                input = self.quoted(input, first, multiline).skip_spaces();
                continue;
            }
            let (bare, rest) = input.split_unescaped(|bytes| stops.find(bytes));
            let bare = bare.trim_end_spaces();
            if !DOTENV {
                self.token(Part::Bare, bare);
            } else {
                self.details(bare, true);
            }
            input = rest;
        }
    }

    fn quoted(&mut self, mut input: Span<'s>, delimiter: u8, multiline: bool) -> Span<'s> {
        let single = delimiter == b'\'';
        let quote = if single { Quote::Single } else { Quote::Double };
        let literal = single && DOTENV;
        let tail = |span: Span<'s>| {
            if literal {
                span.split(span.text.find('\'').unwrap_or(span.text.len()))
                    .1
            } else {
                span.split_unescaped(|bytes| memchr2(delimiter, b'\\', bytes))
                    .1
            }
        };
        let mut closing = tail(input.split(1).1);
        // Only probe beyond the line for a leading quote. Reject the
        // first candidate if it opens a value on the next assignment.
        if multiline
            && closing.text.is_empty()
            && let Some(line) = closing_line(tail(self.source.split(input.range().end).1))
        {
            self.resume = line.range().end;
            let (prefix, _) = self.source.split(self.resume);
            input = prefix.split(input.range().start).1;
            closing = line;
        }
        let (open, rest) = input.split(1);
        let (close, next) = closing.split(usize::from(!closing.text.is_empty()));
        self.token(Part::String(quote), input.before(next));
        self.token(Part::OpenQuote, open);
        if !literal {
            self.details(rest.before(closing), false);
        }
        self.token(Part::CloseQuote, close);
        next
    }

    fn details(&mut self, mut input: Span<'_>, bare: bool) {
        let mut text = input;
        let mut expanded = false;
        let mut escaped = false;
        while let Some(at) = memchr2(b'\\', b'$', input.text.as_bytes()) {
            let candidate = input.split(at).1;
            let (marker, tail) = candidate.split(1);
            input = tail;
            if marker.text == "\\" {
                if tail.text.is_empty() {
                    break;
                }
                let (escape, next) = candidate.split(ascii::next_char(candidate.text, 1));
                if bare {
                    escaped = true;
                } else {
                    self.token(Part::Escape, escape);
                }
                input = next;
                continue;
            }
            if !DOTENV {
                continue;
            }
            let Some((reference, next)) = variable(candidate) else {
                continue;
            };
            if bare {
                if !expanded {
                    self.token(Part::InterpolatedValue, text);
                    expanded = true;
                }
                self.literal(Part::Fragment, text.before(candidate), escaped);
                escaped = false;
            }
            self.reference(reference);
            text = next;
            input = next;
        }
        if bare {
            let part = if expanded {
                Part::Fragment
            } else {
                scalar(text.text)
            };
            self.literal(part, text, escaped);
        }
    }

    fn reference(&mut self, reference: Span<'_>) {
        let braced = reference.text.ends_with('}');
        let (open, rest) = reference.split(1 + usize::from(braced));
        let (name, close) = rest.split(rest.text.len() - usize::from(braced));
        if braced {
            self.token(Part::Expansion, reference);
        } else {
            self.token(Part::Dollar, open);
        }
        self.token(Part::OpenVariable, open);
        self.token(Part::Variable, name);
        self.token(Part::Bracket, close);
        self.token(Part::CloseVariable, close);
    }

    // A bare literal must precede its escapes. Its end is only known at
    // the next valid reference, so revisit just the fragments with escapes.
    fn literal(&mut self, part: Part, mut text: Span<'_>, escaped: bool) {
        self.token(part, text);
        if !escaped {
            return;
        }
        while let Some(at) = memchr::memchr(b'\\', text.text.as_bytes()) {
            let candidate = text.split(at).1;
            if candidate.text.len() == 1 {
                break;
            }
            let (escape, next) = candidate.split(ascii::next_char(candidate.text, 1));
            self.token(Part::Escape, escape);
            text = next;
        }
    }
}

// Reject an incomplete reference without swallowing a later dollar sign.
fn variable(input: Span<'_>) -> Option<(Span<'_>, Span<'_>)> {
    let bytes = input.text.as_bytes();
    let braced = bytes.get(1) == Some(&b'{');
    let start = 1 + usize::from(braced);
    if !matches!(bytes.get(start), Some(b'a'..=b'z' | b'A'..=b'Z' | b'_')) {
        return None;
    }
    let end = start + ascii::word_len(&bytes[start..]);
    if braced && bytes.get(end) != Some(&b'}') {
        return None;
    }
    Some(input.split(end + usize::from(braced)))
}

fn scalar(text: &str) -> Part {
    if decimal(text) {
        Part::Number
    } else if text.eq_ignore_ascii_case("true") || text.eq_ignore_ascii_case("false") {
        Part::Boolean
    } else {
        Part::Bare
    }
}

fn closing_line(candidate: Span<'_>) -> Option<Span<'_>> {
    if candidate.text.is_empty() {
        return None;
    }
    let end = ascii::line_end(candidate.text.as_bytes());
    let (line, _) = candidate.split(end);
    let suffix = line.split(1).1.skip_spaces();
    (suffix.text.is_empty() || suffix.text.starts_with('#')).then_some(line)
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
