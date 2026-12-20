use super::{Definition, Kind, Part, Sink, go, markup};
use crate::{ascii, code};

fn declaration(source: &str, at: usize) -> Option<(Definition, usize)> {
    let tail = &source[at..];
    let (def, width) = if tail.starts_with("templ") {
        (Definition::Html, 5)
    } else if tail.starts_with("css") {
        (Definition::Css, 3)
    } else if tail.starts_with("script") {
        (Definition::Script, 6)
    } else {
        return None;
    };
    let start = at + width;
    let name = start + ascii::skip_spaces(&source.as_bytes()[start..]);
    (name > start
        && (go::is_name(source, name)
            || def == Definition::Html && source[name..].starts_with('(')))
    .then_some((def, start))
}

/// Emit leading Go and all non-markup declarations. On success leave the
/// declaration and its body open for the markup visitor.
pub(super) fn until_body<'s>(
    source: &'s str,
    start: usize,
    sink: &mut impl Sink<Part<'s>>,
) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut at = start;
    let mut plain = at;
    let mut depth = 0usize;
    let mut first = true;
    while let Some(&ch) = bytes.get(at) {
        if ch.is_ascii_whitespace() {
            first |= matches!(ch, b'\r' | b'\n');
            at += 1;
            continue;
        }
        if first
            && depth == 0
            && let Some((def, end)) = declaration(source, at)
        {
            go::scan(source, plain..at, false, sink);
            sink.open(Part::Definition(def), at);
            sink.token(Part::Keyword, at..end);
            at = header(source, end, def, sink);
            let brace = at + ascii::skip_spaces(&bytes[at..]);
            if bytes.get(brace) == Some(&b'{') {
                sink.open(Part::Body(def), at);
                sink.token(Part::Go(go::Token::Punctuation("{")), brace..brace + 1);
                let close = match def {
                    Definition::Html => return Some(brace + 1),
                    Definition::Css => css(source, brace + 1, sink),
                    Definition::Script => {
                        let end = markup::balanced_end(source, brace);
                        let stop = end - usize::from(bytes.get(end - 1) == Some(&b'}'));
                        markup::expression(source, brace + 1..stop, sink, Part::Markup);
                        stop
                    }
                };
                at = close + usize::from(bytes.get(close) == Some(&b'}'));
                if at > close {
                    sink.token(Part::Go(go::Token::Punctuation("}")), close..at);
                }
                sink.close(at);
            }
            sink.close(at);
            plain = at;
        } else if let Some(end) = go::literal(source, at) {
            at = end;
        } else {
            match ch {
                b'{' | b'(' | b'[' => depth += 1,
                b'}' | b')' | b']' => depth = depth.saturating_sub(1),
                _ => {}
            }
            at += 1;
        }
        first = false;
    }
    go::scan(source, plain..at, false, sink);
    None
}

fn header<'s>(
    source: &'s str,
    end: usize,
    def: Definition,
    sink: &mut impl Sink<Part<'s>>,
) -> usize {
    let bytes = source.as_bytes();
    let mut at = end + ascii::skip_spaces(&bytes[end..]);
    if bytes.get(at) == Some(&b'(') {
        let stop = go::close(source, at);
        let after = stop + usize::from(stop < source.len());
        go::scan(source, at..after, true, sink);
        at = after + ascii::skip_spaces(&bytes[after..]);
    }
    if !go::is_name(source, at) {
        return at;
    }
    let name = code::ident_end(source, at, b"");
    sink.token(Part::Component, at..name);
    at = name;
    for (ch, part) in [(b'[', Part::TypeParams), (b'(', Part::Params(def))] {
        at += ascii::skip_spaces(&bytes[at..]);
        if bytes.get(at) != Some(&ch) {
            continue;
        }
        let close = go::close(source, at);
        sink.token(
            Part::Go(go::Token::Punctuation(&source[at..at + 1])),
            at..at + 1,
        );
        sink.open(part, at + 1);
        go::scan(source, at + 1..close, true, sink);
        at = close + usize::from(close < source.len());
        if at > close {
            sink.token(
                Part::Go(go::Token::Punctuation(&source[close..at])),
                close..at,
            );
        }
        sink.close(at);
    }
    at
}

// The deprecated css form contains a property list. Values are a Go hole
// or one literal node, while <style> contents use the normal CSS scanner.
fn css<'s>(source: &'s str, mut at: usize, sink: &mut impl Sink<Part<'s>>) -> usize {
    let bytes = source.as_bytes();
    while let Some(&ch) = bytes.get(at) {
        if ch == b'}' {
            break;
        }
        if let Some(end) = go::literal(source, at) {
            go::scan(source, at..end, false, sink);
            at = end;
            continue;
        }
        if !ch.is_ascii_alphabetic() && !matches!(ch, b'-' | b'_') {
            at += 1;
            continue;
        }
        let end = code::ident_end(source, at, b"-");
        let colon = end + ascii::skip_spaces(&bytes[end..]);
        if bytes.get(colon) != Some(&b':') {
            at = end;
            continue;
        }
        sink.open(Part::Property, super::body::before_indent(bytes, at));
        sink.token(Part::PropertyName, at..end);
        at = colon + 1 + ascii::skip_spaces(&bytes[colon + 1..]);
        if bytes.get(at) == Some(&b'{') {
            let close = go::close(source, at);
            let after = close + usize::from(close < source.len());
            sink.open(Part::CssExpression, at);
            sink.token(Part::Capture(Kind::Method), at..after);
            sink.token(Part::Capture(Kind::Embedded), at..after);
            go::scan(source, at..after, false, sink);
            at = after;
        } else {
            sink.open(Part::CssConstant, at);
            let start = at;
            while let Some(&b) = bytes.get(at) {
                if matches!(b, b';' | b'}' | b'\r' | b'\n') {
                    break;
                }
                at = go::literal(source, at).unwrap_or(at + 1);
            }
            sink.token(Part::CssValue, start..at);
        }
        if bytes.get(at) == Some(&b';') {
            sink.token(Part::Semicolon, at..at + 1);
            at += 1;
        }
        sink.close(at);
        sink.close(at);
    }
    at
}
