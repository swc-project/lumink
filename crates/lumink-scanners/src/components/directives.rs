use std::ops::Range;

use super::{Argument, Part, Token, scan::expression};
use crate::{ascii, code, markup, projection::Sink};

pub(super) fn attribute<'s>(
    source: &'s str,
    range: Range<usize>,
    component: bool,
    token: Token<'s>,
    sink: &mut impl Sink<Part<'s>>,
) {
    let name = &source[range.clone()];
    let Some((prefix, rest)) = name.split_once(':') else {
        sink.token(Part::Html(token), range.clone());
        if component {
            sink.token(Part::Property, range);
        }
        return;
    };
    let colon = range.start + prefix.len();
    sink.token(Part::Directive(prefix), range.start..colon);
    sink.token(Part::Colon, colon..colon + 1);
    let mut parts = rest.split('|');
    let argument = parts.next().unwrap();
    let mut at = colon + 1 + argument.len();
    let assigned = source[range.end..].trim_ascii_start().starts_with('=');
    let kind = match prefix {
        "bind" if assigned && argument == "this" => Argument::This,
        "bind" if assigned => Argument::Name,
        "class" if assigned => Argument::Class,
        "style" if assigned => Argument::Style,
        "on" => Argument::Name,
        "use" | "in" | "out" | "transition" | "animate" => Argument::Action,
        _ => Argument::Parameter,
    };
    sink.token(Part::Argument(kind), colon + 1..at);
    if component {
        sink.token(Part::Property, colon + 1..at);
    }
    for modifier in parts {
        sink.token(Part::Pipe, at..at + 1);
        at += 1;
        sink.token(Part::Modifier, at..at + modifier.len());
        at += modifier.len();
    }
}

fn space(source: &str, at: usize) -> usize {
    source.len() - source[at..].trim_ascii_start().len()
}

/// Return only recognized Svelte heads. In particular, a JavaScript regexp
/// or comment after the opening brace is not a block terminator.
pub(super) fn special<'s>(
    source: &'s str,
    start: usize,
    attribute: bool,
    sink: &mut impl Sink<Part<'s>>,
) -> Option<usize> {
    let marker = space(source, start + 1);
    let sigil = *source.as_bytes().get(marker)?;
    if !matches!(sigil, b'#' | b':' | b'/' | b'@') {
        return None;
    }
    let word = marker + 1;
    let mut body = word + ascii::word_len(&source.as_bytes()[word..]);
    let mut name = &source[word..body];
    match (attribute, sigil, name) {
        (false, b'#' | b'/', "if" | "each" | "key" | "await" | "snippet")
        | (false, b'@', "html" | "const" | "debug" | "render")
        | (false, b':', "then" | "catch")
        | (true, b'@', "attach") => {}
        (false, b':', "else") => {
            let next = space(source, body);
            if next > body
                && source[next..].starts_with("if")
                && source
                    .as_bytes()
                    .get(next + 2)
                    .is_none_or(|c| !c.is_ascii_alphanumeric() && *c != b'_')
            {
                name = "else if";
                body = next + 2;
            }
        }
        _ => return None,
    }

    // A slash in a closing tag belongs to Svelte, not the expression.
    let end = if sigil == b'/' {
        let close = space(source, body);
        if close < source.len() && source.as_bytes()[close] != b'}' {
            return None;
        }
        close + usize::from(close < source.len())
    } else {
        markup::balanced_end(source, start)
    };
    let close = end - usize::from(source.as_bytes()[end - 1] == b'}');
    if name == "attach" {
        let arg = space(&source[..close], body);
        sink.token(Part::AttachPrefix, start..arg);
        sink.token(Part::Attribute, start..start + 1);
        sink.token(Part::AttachMark, marker..word);
        sink.token(Part::AttachKeyword, word..body);
        expression(source, arg..close, sink);
        sink.token(Part::Attribute, close..end);
        return Some(end);
    }
    sink.token(Part::Block(name, sigil), start..end);
    sink.token(Part::Open, start..start + 1);
    sink.token(Part::Marker, marker..word);
    sink.token(Part::Keyword(name), word..body);
    if sigil != b'/' && body < close {
        special_body(&source[..close], name, body, sink);
    }
    sink.token(Part::Close, close..end);
    Some(end)
}

fn special_body<'s>(source: &'s str, name: &str, body: usize, sink: &mut impl Sink<Part<'s>>) {
    let start = space(source, body);
    let end = source.len();
    match name {
        "each" | "await" => {
            if let Some(key) = separator(source, start, name == "each") {
                let lhs = source[..key.start].trim_ascii_end().len();
                expression(source, start..lhs, sink);
                sink.token(Part::Binding(&source[key.clone()]), key.clone());
                if name == "each" {
                    each_pattern(source, key.end, sink);
                } else {
                    expression(source, key.end..end, sink);
                }
            } else {
                expression(source, start..end, sink);
            }
        }
        "snippet" | "const" => {
            let ident = code::ident_end(source, start, b"$");
            if ident == start {
                expression(source, body..end, sink);
                return;
            }
            if name == "snippet" {
                sink.token(Part::Expression, body..end);
                sink.token(Part::Snippet, start..ident);
                markup::ts_expression(source, ident..end, sink, Part::Markup);
            } else {
                sink.token(Part::Constant, start..ident);
                expression(source, space(source, ident)..end, sink);
            }
        }
        _ => expression(source, body..end, sink),
    }
}

// Only top-level separators bind variables. Skip grouped expressions and
// strings so e.g. rows.filter(x => x.label === ' as ') stays together.
// Keep the last top-level 'as' to permit TypeScript assertions in the list.
fn separator(source: &str, mut at: usize, each: bool) -> Option<Range<usize>> {
    let bytes = source.as_bytes();
    let mut last = None;
    while at < bytes.len() {
        match bytes[at] {
            b'(' | b'{' | b'[' => at = markup::balanced_end(source, at),
            b'\'' | b'"' | b'`' => at = markup::quoted_end(source, at),
            b'/' if bytes[at..].starts_with(b"/*") => {
                at = code::block_comment_end(bytes, at, false)
            }
            b'/' if bytes[at..].starts_with(b"//") => at += ascii::line_end(&bytes[at..]),
            c if c.is_ascii_whitespace() => {
                at = space(source, at);
                let end = at + ascii::word_len(&bytes[at..]);
                if bytes.get(end).is_some_and(u8::is_ascii_whitespace)
                    && matches!(
                        (each, &source[at..end]),
                        (true, "as") | (false, "then" | "catch")
                    )
                {
                    last = Some(at..end);
                }
                at = end;
            }
            _ => at += 1,
        }
    }
    last
}

fn each_pattern<'s>(source: &'s str, mut start: usize, sink: &mut impl Sink<Part<'s>>) {
    let mut at = start;
    while at < source.len() {
        match source.as_bytes()[at] {
            b'{' | b'[' => at = markup::balanced_end(source, at),
            b',' => {
                expression(source, start..at, sink);
                sink.token(Part::Comma, at..at + 1);
                at += 1;
                start = at;
            }
            b'(' => {
                expression(source, start..at, sink);
                let end = markup::balanced_end(source, at);
                let close = end - usize::from(source.as_bytes()[end - 1] == b')');
                sink.token(Part::KeyParen, at..at + 1);
                expression(source, at + 1..close, sink);
                sink.token(Part::KeyParen, close..end);
                at = end;
                start = end;
            }
            _ => at += 1,
        }
    }
    expression(source, start..source.len(), sink);
}
