//! The Go fragments in a templ document are often expressions or incomplete
//! declarations. Consume just the lexical boundaries needed by the host.

use super::{Kind, Part, Sink};
use crate::{ascii, code};
use memchr::memchr;
use std::ops::Range;

#[derive(Clone, Copy)]
pub(super) enum Token<'s> {
    Word(&'s str, Role),
    Punctuation(&'s str),
    Number(&'s str),
    Comment(bool),
    CommentMark,
    Quoted(u8),
    QuoteBegin,
    QuoteEnd,
    Escape,
    Rune,
    ImportPath,
}

#[derive(Clone, Copy)]
pub(super) enum Role {
    Keyword,
    Package,
    Qualifier,
    Type,
    TypeDeclaration,
    ConstDeclaration,
    StructField,
    Parameter,
    Variable,
    Assignment,
    Field,
    Declaration,
    Function,
    Method,
    Constant,
}

impl Token<'_> {
    pub(super) fn zed(self) -> Option<Kind> {
        Some(match self {
            Self::Word(_, role) => match role {
                Role::Keyword => Kind::Keyword,
                Role::Package | Role::Qualifier => Kind::Module,
                Role::Type | Role::TypeDeclaration => Kind::Type,
                Role::Parameter => Kind::Parameter,
                Role::Variable | Role::Assignment | Role::ConstDeclaration => Kind::Variable,
                Role::Field | Role::StructField | Role::Method => Kind::VariableMember,
                Role::Declaration => Kind::Function,
                Role::Function => Kind::Call,
                Role::Constant => Kind::BuiltinConstant,
            },
            Self::Punctuation("(" | ")" | "[" | "]" | "{" | "}") => Kind::Bracket,
            Self::Punctuation("." | "," | ";" | ":") => return None,
            Self::Punctuation(_) => Kind::Operator,
            Self::Number(_) => Kind::Number,
            Self::Comment(_) => Kind::Comment,
            Self::Quoted(_) => Kind::String,
            Self::Escape => Kind::Escape,
            Self::QuoteBegin
            | Self::QuoteEnd
            | Self::ImportPath
            | Self::Rune
            | Self::CommentMark => return None,
        })
    }
}

pub(super) fn is_name(source: &str, at: usize) -> bool {
    source.as_bytes().get(at).is_some_and(|&b| {
        b == b'_'
            || b.is_ascii_alphabetic()
            || !b.is_ascii() && source[at..].starts_with(unicode_ident::is_xid_start)
    })
}

/// Skip delimited constructs before interpreting braces or embedded HTML.
/// In particular, a backslash has no special meaning in a Go raw string.
pub(super) fn literal(source: &str, at: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    Some(match bytes[at] {
        b'`' => memchr(b'`', &bytes[at + 1..]).map_or(bytes.len(), |n| at + 2 + n),
        b'"' | b'\'' => code::quoted_end(source, at),
        b'/' if bytes.get(at + 1) == Some(&b'/') => at + ascii::line_end(&bytes[at..]),
        b'/' if bytes.get(at + 1) == Some(&b'*') => code::block_comment_end(bytes, at, false),
        _ => return None,
    })
}

/// Return the offset of the matching closer, or the end of the input.
pub(super) fn close(source: &str, start: usize) -> usize {
    let bytes = source.as_bytes();
    let open = bytes[start];
    let close = match open {
        b'(' => b')',
        b'[' => b']',
        _ => b'}',
    };
    let mut at = start + 1;
    let mut depth = 1usize;
    while let Some(&b) = bytes.get(at) {
        if let Some(end) = literal(source, at) {
            at = end;
            continue;
        }
        if b == open {
            depth += 1;
        } else if b == close {
            depth -= 1;
            if depth == 0 {
                break;
            }
        }
        at += 1;
    }
    at
}

fn punctuation_len(bytes: &[u8]) -> usize {
    match bytes {
        [b'.', b'.', b'.', ..]
        | [b'<', b'<', b'=', ..]
        | [b'>', b'>', b'=', ..]
        | [b'&', b'^', b'=', ..] => 3,
        [
            b'+' | b'-' | b'*' | b'/' | b'%' | b'&' | b'|' | b'^' | b'<' | b'>' | b'=' | b'!'
            | b':',
            b'=',
            ..,
        ]
        | [b'<', b'-', ..]
        | [b'&', b'^', ..] => 2,
        [a, b, ..] if a == b && matches!(a, b'+' | b'-' | b'&' | b'|' | b'<' | b'>') => 2,
        _ => 1,
    }
}

fn classify(word: &str, prev: &str, next: &[u8], param: bool) -> Role {
    if prev == "." {
        return if next.starts_with(b"(") {
            Role::Method
        } else {
            Role::Field
        };
    }
    match word {
        "break" | "case" | "chan" | "const" | "continue" | "default" | "defer" | "else"
        | "fallthrough" | "for" | "func" | "go" | "goto" | "if" | "import" | "interface"
        | "map" | "package" | "range" | "return" | "select" | "struct" | "switch" | "type"
        | "var" => Role::Keyword,
        "true" | "false" | "iota" | "nil" => Role::Constant,
        _ if prev == "package" => Role::Package,
        _ if prev == "func" => Role::Declaration,
        _ if prev == "type" => Role::TypeDeclaration,
        _ if prev == "for" && next.starts_with(b",") => Role::Assignment,
        _ if param
            && (next.starts_with(b"...") || !matches!(next.first(), None | Some(b')' | b'.'))) =>
        {
            Role::Parameter
        }
        _ if next.starts_with(b"(") => Role::Function,
        _ if next.starts_with(b":=") || next.starts_with(b"=") && !next.starts_with(b"==") => {
            Role::Assignment
        }
        "bool" | "byte" | "rune" | "error" | "string" | "int" | "int8" | "int16" | "int32"
        | "int64" | "uint" | "uint8" | "uint16" | "uint32" | "uint64" | "uintptr" | "float32"
        | "float64" | "complex64" | "complex128" | "any" | "comparable" => Role::Type,
        _ => Role::Variable,
    }
}

fn escape_end(source: &str, at: usize, end: usize) -> usize {
    let bytes = source.as_bytes();
    let Some(&prefix) = bytes[at + 1..end].first() else {
        return end;
    };
    let count = match prefix {
        b'x' | b'0'..=b'7' => 2,
        b'u' => 4,
        b'U' => 8,
        _ => 0,
    };
    let tail = ascii::next_char(source, at + 1);
    tail + bytes[tail..end]
        .iter()
        .take(count)
        .take_while(|b| b.is_ascii_hexdigit())
        .count()
}

fn emit_literal<'s>(
    source: &'s str,
    range: Range<usize>,
    import: bool,
    sink: &mut impl Sink<Part<'s>>,
) {
    let bytes = source.as_bytes();
    let Range { start, end } = range;
    let mark = bytes[start];
    if mark == b'/' {
        let block = bytes[start + 1] == b'*';
        sink.token(Part::Go(Token::Comment(block)), range);
        sink.token(Part::Go(Token::CommentMark), start..start + 2);
        if block && end >= start + 4 && &bytes[end - 2..end] == b"*/" {
            sink.token(Part::Go(Token::CommentMark), end - 2..end);
        }
        return;
    }

    sink.token(Part::Go(Token::Quoted(mark)), range);
    sink.token(Part::Go(Token::QuoteBegin), start..start + 1);
    let mut at = start + 1;
    if mark == b'`' {
        at = end - usize::from(end > at && bytes[end - 1] == mark);
    } else {
        while at < end && bytes[at] != mark {
            if bytes[at] == b'\\' {
                let next = escape_end(source, at, end);
                sink.token(Part::Go(Token::Escape), at..next);
                at = next;
            } else {
                let text = at;
                while at < end && bytes[at] != b'\\' && bytes[at] != mark {
                    at += 1;
                }
                if import || mark == b'\'' {
                    let role = if import {
                        Token::ImportPath
                    } else {
                        Token::Rune
                    };
                    sink.token(Part::Go(role), text..at);
                }
            }
        }
    }
    if at < end {
        sink.token(Part::Go(Token::QuoteEnd), at..end);
    }
}

pub(super) fn scan<'s, S: Sink<Part<'s>>>(
    source: &'s str,
    range: Range<usize>,
    params: bool,
    sink: &mut S,
) {
    let s = &source[..range.end];
    let bytes = s.as_bytes();
    let mut at = range.start;
    let mut prev = "";
    let mut param = params;
    let mut depth = 0usize;
    let mut imports = false;
    let mut fields = None;
    let mut const_group = None;
    let mut const_list = false;
    let mut const_end = false;
    let mut first = true;
    while let Some(&ch) = bytes.get(at) {
        let start = at;
        if ch.is_ascii_whitespace() {
            first |= matches!(ch, b'\r' | b'\n');
            at += 1;
            continue;
        }
        if let Some(end) = literal(s, at) {
            emit_literal(s, at..end, prev == "import" || imports, sink);
            if ch != b'/' {
                const_end = true;
            }
            at = end;
            continue;
        }
        let token = if is_name(s, at) {
            at = code::ident_end(s, at, b"");
            let word = &s[start..at];
            let next = &bytes[at + ascii::skip_spaces(&bytes[at..])..];
            let mut role = if prev == "const"
                || const_list
                || const_group == Some(depth) && (prev == "(" || first && const_end)
            {
                Role::ConstDeclaration
            } else {
                classify(word, prev, next, param)
            };
            const_list = matches!(role, Role::ConstDeclaration) && next.starts_with(b",");
            if fields == Some(depth) && first && matches!(role, Role::Variable) {
                role = Role::StructField;
            } else if params && next.starts_with(b".") && !next.starts_with(b"...") {
                role = Role::Qualifier;
            } else if params
                && (prev == "."
                    || !param && matches!(role, Role::Variable) && (depth == 0 || prev == "["))
            {
                role = Role::Type;
            }
            if matches!(role, Role::Parameter | Role::Type) {
                param = false;
            }
            Token::Word(word, role)
        } else if ch.is_ascii_digit()
            || ch == b'.' && bytes.get(at + 1).is_some_and(u8::is_ascii_digit)
        {
            at = code::number_end(bytes, at, true);
            if bytes.get(at) == Some(&b'i') {
                at += 1;
            }
            Token::Number(&s[start..at])
        } else if ch.is_ascii() {
            at += punctuation_len(&bytes[at..]);
            if ch == b'(' && prev == "import" {
                imports = true;
            }
            match ch {
                b'(' if prev == "const" => {
                    depth += 1;
                    const_group = Some(depth);
                }
                b'{' if prev == "struct" => {
                    depth += 1;
                    fields = Some(depth);
                }
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => {
                    if const_group == Some(depth) {
                        const_group = None;
                    }
                    if fields == Some(depth) {
                        fields = None;
                    }
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        imports = false;
                    }
                }
                b',' if depth == 0 => param = params,
                _ => {}
            }
            Token::Punctuation(&s[start..at])
        } else {
            at = ascii::next_char(s, at);
            continue;
        };
        // A newline after an operator continues the current initializer.
        if const_group == Some(depth) {
            const_end = matches!(
                token,
                Token::Word(..) | Token::Number(_) | Token::Punctuation(")" | "]" | "}" | ";")
            );
        }
        let span = start..at;
        sink.token(Part::Go(token), span.clone());
        // Some Zed rules capture both a general role and a more specific one.
        if !S::SCOPES
            && let Token::Word(_, role) = token
        {
            let overlays: &[Kind] = match role {
                Role::Package | Role::Qualifier => &[Kind::Type],
                Role::Parameter => &[Kind::Variable],
                Role::Field | Role::StructField => &[Kind::Property],
                Role::Method => &[Kind::Property, Kind::Method, Kind::Call, Kind::Function],
                Role::Function => &[Kind::Function],
                _ => &[],
            };
            for &kind in overlays {
                sink.token(Part::Capture(kind), span.clone());
            }
        }
        prev = &s[span];
        first = matches!(prev, "{" | ";");
    }
}
