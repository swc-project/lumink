//! A Vue directive owns its value. Split shorthand, dynamic arguments
//! and modifiers before scanning the attribute expression as TypeScript.

use std::ops::Range;

use super::{Part, Sink, markup, value_end};

pub(super) fn name(tail: &str) -> Option<&str> {
    let byte = *tail.as_bytes().first()?;
    if !matches!(byte, b':' | b'.' | b'@' | b'#') && !tail.starts_with("v-") {
        return None;
    }
    let end = tail
        .as_bytes()
        .iter()
        .position(|b| {
            b.is_ascii_whitespace() || matches!(b, b'=' | b'<' | b'>' | b'/' | b'\'' | b'"')
        })
        .unwrap_or(tail.len());
    Some(&tail[..end])
}

fn spaces(bytes: &[u8], mut at: usize) -> usize {
    while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
        at += 1;
    }
    at
}

pub(super) fn scan<'s>(
    source: &'s str,
    start: usize,
    name: &'s str,
    sink: &mut impl Sink<Part<'s>>,
) -> usize {
    let bytes = source.as_bytes();
    let end = start + name.len();
    sink.open(Part::Directive(name), start);
    parts(source, start, name, sink);
    let equal = spaces(bytes, end);
    if bytes.get(equal) != Some(&b'=') {
        sink.close(end);
        return end;
    }
    sink.token(Part::Equals, equal..equal + 1);
    let value = spaces(bytes, equal + 1);
    let quote = match bytes.get(value) {
        Some(&q @ (b'\'' | b'"' | 96)) => q,
        _ => 0,
    };
    let limit = value_end(source, value, quote);
    let body = value + usize::from(quote != 0);
    if quote != 0 {
        sink.open(Part::Binding, value);
        sink.token(Part::Quote(true), value..body);
    }
    expression(source, body..limit, sink);
    let mut next = limit;
    if quote != 0 {
        if limit < source.len() {
            next += 1;
            sink.token(Part::Quote(false), limit..next);
        }
        sink.close(next);
    }
    sink.close(next);
    next
}

fn expression<'s>(source: &'s str, range: Range<usize>, sink: &mut impl Sink<Part<'s>>) {
    let end = range.end;
    sink.open(Part::Expression, range.start);
    markup::ts_expression(source, range, sink, Part::Html);
    sink.close(end);
}

fn parts<'s>(source: &'s str, start: usize, name: &'s str, sink: &mut impl Sink<Part<'s>>) {
    let end = start + name.len();
    let bytes = source.as_bytes();
    let mut at = start;
    if name.starts_with("v-") {
        at += name.find([':', '.']).unwrap_or(name.len());
        sink.token(Part::DirectiveName(&source[start..at]), start..at);
        if at == end || bytes[at] != b':' {
            modifiers(source, at, end, sink);
            return;
        }
        sink.token(Part::Colon, at..at + 1);
    } else {
        sink.token(Part::Shorthand(bytes[at]), at..at + 1);
    }
    at += 1;
    if at < end && bytes[at] == b'[' {
        sink.token(Part::ArgumentEdge, at..at + 1);
        let next = markup::balanced_end(&source[..end], at);
        let closed = bytes[next - 1] == b']';
        let last = next - usize::from(closed);
        expression(source, at + 1..last, sink);
        if closed {
            sink.token(Part::ArgumentEdge, last..next);
        }
        at = next;
    } else {
        let last = source[at..end].find('.').map_or(end, |n| at + n);
        sink.token(Part::Argument, at..last);
        at = last;
    }
    modifiers(source, at, end, sink);
}

fn modifiers<'s>(source: &'s str, mut at: usize, end: usize, sink: &mut impl Sink<Part<'s>>) {
    while at < end {
        if source.as_bytes()[at] == b'.' {
            sink.token(Part::ModifierDot, at..at + 1);
            at += 1;
        }
        let last = source[at..end].find('.').map_or(end, |n| at + n);
        sink.token(Part::Modifier, at..last);
        at = last;
    }
}
