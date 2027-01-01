//! Attribute bindings own the complete name and value. Normal attributes,
//! including #references and let- names, keep the HTML value rules.

use std::ops::Range;

use super::{Context, Part, Sink, expression, spaces};
use crate::code;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Binding {
    Property,
    Event,
    TwoWay,
    Structural,
}

struct Key {
    kind: Binding,
    name: Range<usize>,
    end: usize,
}

fn key(source: &str, at: usize) -> Option<Key> {
    let bytes = source.as_bytes();
    let start = at
        + if bytes[at..].starts_with(b"data-") {
            5
        } else {
            0
        };
    let (kind, prefix, suffix): (_, _, &[u8]) = match &bytes[start..] {
        [b'[', b'(', ..] => (Binding::TwoWay, 2, b")]"),
        [b'[', ..] => (Binding::Property, 1, b"]"),
        [b'(', ..] => (Binding::Event, 1, b")"),
        [b'*', ..] => (Binding::Structural, 1, b""),
        tail if tail.starts_with(b"bindon-") => (Binding::TwoWay, 7, b""),
        tail if tail.starts_with(b"bind-") => (Binding::Property, 5, b""),
        tail if tail.starts_with(b"on-") => (Binding::Event, 3, b""),
        _ => return None,
    };
    let mut name = start + prefix;
    if !suffix.is_empty() {
        name = spaces(bytes, name);
    }
    let stop = code::ident_end(source, name, b"@-.:$%");
    if stop == name {
        return None;
    }
    let mut end = stop;
    if !suffix.is_empty() {
        end = spaces(bytes, stop);
        if !bytes[end..].starts_with(suffix) {
            return None;
        }
        end += suffix.len();
    }
    Some(Key {
        kind,
        name: name..stop,
        end,
    })
}

pub(super) fn value_end(bytes: &[u8], mut at: usize, quote: Option<u8>) -> usize {
    if let Some(q) = quote {
        return memchr::memchr(q, &bytes[at..]).map_or(bytes.len(), |n| at + n);
    }
    while let Some(&ch) = bytes.get(at) {
        if ch.is_ascii_whitespace()
            || matches!(ch, b'<' | b'>' | b'\'' | b'"')
            || bytes[at..].starts_with(b"/>")
        {
            break;
        }
        at += 1;
    }
    at
}

pub(super) fn attribute<'s>(
    source: &'s str,
    at: usize,
    sink: &mut impl Sink<Part<'s>>,
) -> Option<usize> {
    let Key { kind, name, end } = key(source, at)?;
    let bytes = source.as_bytes();
    sink.open(Part::Binding(kind), at);
    sink.token(Part::Key(kind), at..end);
    sink.token(Part::KeyBegin, at..name.start);
    let key = &source[name.clone()];
    sink.token(Part::KeyName(key), name.clone());
    let mut parts = key.split('.');
    let base = parts.next().unwrap();
    let mut dot = name.start + base.len();
    for part in parts {
        sink.token(Part::KeyDot, dot..dot + 1);
        let start = dot + 1;
        dot = start + part.len();
        if base != "class" && !(base == "style" && matches!(part, "px" | "%")) {
            sink.token(Part::Property, start..dot);
        }
    }
    sink.token(Part::KeyEnd, name.end..end);
    let equals = spaces(bytes, end);
    if bytes.get(equals) != Some(&b'=') {
        sink.close(end);
        return Some(end);
    }
    sink.token(Part::Equals, equals..equals + 1);
    let value = spaces(bytes, equals + 1);
    let context = if kind == Binding::Structural {
        Context::Structural
    } else {
        Context::Binding
    };
    let quote = bytes
        .get(value)
        .copied()
        .filter(|c| matches!(c, b'"' | b'\''));
    let start = value + usize::from(quote.is_some());
    let stop = value_end(bytes, start, quote);
    let end = stop + usize::from(quote.is_some() && stop < bytes.len());
    sink.token(Part::QuoteBegin, value..start);
    expression(source, start..stop, context, sink);
    sink.token(Part::QuoteEnd, stop..end);
    sink.close(end);
    Some(end)
}
