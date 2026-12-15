//! Resolve TOML syntax roles once while the push parser emits source spans.

use lumink_core::ByteRange;
use toml_parser::{
    Raw, Source,
    decoder::{Encoding, IntegerRadix, ScalarKind},
    lexer::Token,
    parser::{Event, EventKind, RecursionGuard, parse_document},
};

#[derive(Clone, Copy)]
pub(super) enum Header {
    Table,
    ArrayOfTables,
}

#[derive(Clone, Copy)]
pub(super) enum Kind {
    HeaderOpen(Header),
    HeaderClose(Header),
    Key(Option<Header>),
    Dot,
    Equals,
    Comma,
    ArrayOpen,
    ArrayClose,
    InlineTableOpen,
    InlineTableClose,
    String(Encoding),
    Boolean,
    Integer(IntegerRadix),
    Float,
    DateTime,
    Comment,
    Newline,
}

pub(super) fn project(
    source: Source<'_>,
    tokens: &[Token],
    mut emit: impl FnMut(Kind, ByteRange, &str),
) {
    use EventKind as E;
    let mut header = None;
    let mut receive = |event: Event| {
        let span = event.span();
        // Recovery inserts placeholders for missing tokens. Keep both ends
        // of a container balanced even when only one delimiter was typed.
        if span.is_empty()
            && !matches!(
                event.kind(),
                E::ArrayOpen | E::ArrayClose | E::InlineTableOpen | E::InlineTableClose
            )
        {
            return;
        }
        let kind = match event.kind() {
            E::StdTableOpen | E::ArrayTableOpen => {
                let table = if event.kind() == E::StdTableOpen {
                    Header::Table
                } else {
                    Header::ArrayOfTables
                };
                header = Some(table);
                Kind::HeaderOpen(table)
            }
            E::StdTableClose | E::ArrayTableClose => {
                let Some(table) = header.take() else { return };
                Kind::HeaderClose(table)
            }
            E::SimpleKey => Kind::Key(header),
            E::KeySep => Kind::Dot,
            E::KeyValSep => Kind::Equals,
            E::ValueSep => Kind::Comma,
            E::ArrayOpen => Kind::ArrayOpen,
            E::ArrayClose => Kind::ArrayClose,
            E::InlineTableOpen => Kind::InlineTableOpen,
            E::InlineTableClose => Kind::InlineTableClose,
            E::Comment => Kind::Comment,
            E::Newline => {
                // An unterminated header can recover without a closing event.
                header = None;
                Kind::Newline
            }
            E::Whitespace | E::Error => return,
            E::Scalar => {
                let Some(kind) = event
                    .encoding()
                    .map(Kind::String)
                    .or_else(|| source.get(event).and_then(scalar))
                else {
                    return;
                };
                kind
            }
        };
        emit(
            kind,
            (span.start() as u32..span.end() as u32).into(),
            &source.input()[span.start()..span.end()],
        );
    };
    // Use the same nesting limit as toml and toml_edit.
    let mut receiver = RecursionGuard::new(&mut receive, 80);
    parse_document(tokens, &mut receiver, &mut ());
}

fn scalar(raw: Raw<'_>) -> Option<Kind> {
    let mut error = None;
    let kind = raw.decode_scalar(&mut (), &mut error);
    if error.is_some() {
        return None;
    }
    Some(match kind {
        ScalarKind::Boolean(_) => Kind::Boolean,
        ScalarKind::Integer(radix) => Kind::Integer(radix),
        ScalarKind::Float => Kind::Float,
        ScalarKind::DateTime => Kind::DateTime,
        ScalarKind::String => return None,
    })
}

pub(super) enum DateTimeKind {
    Date,
    Time,
    Local { separator: u8 },
    Offset,
}

// Tombi and TextMate distinguish four spellings. Trust the parser's
// DateTime classification even while a literal is incomplete.
pub(super) fn date_time_kind(text: &str) -> DateTimeKind {
    let bytes = text.as_bytes();
    let Some([separator @ (b'T' | b't' | b' '), time @ ..]) = bytes.get(10..) else {
        return if bytes.get(2) == Some(&b':') {
            DateTimeKind::Time
        } else {
            DateTimeKind::Date
        };
    };
    match time {
        [.., b'Z' | b'z'] | [.., b'+' | b'-', _, _, b':', _, _] => DateTimeKind::Offset,
        _ => DateTimeKind::Local {
            separator: *separator,
        },
    }
}

#[derive(Clone, Copy)]
pub(super) enum Escape {
    Valid,
    TextMateOnly,
    Invalid,
}

pub(super) fn escapes(text: &str, start: u32, mut emit: impl FnMut(ByteRange, Escape)) {
    let mut chars = text.char_indices().peekable();
    while let Some((offset, ch)) = chars.next() {
        if ch != '\\' {
            continue;
        }
        let Some((index, escaped)) = chars.next() else {
            break;
        };
        let mut end = index + escaped.len_utf8();
        let kind = match escaped {
            '"' | '\\' | 'b' | 'e' | 'f' | 'n' | 'r' | 't' | '\n' => Escape::Valid,
            '\r' if chars.next_if(|&(_, next)| next == '\n').is_some() => {
                end += 1;
                Escape::Valid
            }
            'x' | 'u' | 'U' => {
                let digits = match escaped {
                    'x' => 2,
                    'u' => 4,
                    _ => 8,
                };
                if text
                    .as_bytes()
                    .get(end..end + digits)
                    .is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit))
                {
                    chars.nth(digits - 1);
                    end += digits;
                    Escape::Valid
                } else {
                    Escape::Invalid
                }
            }
            '/' | ' ' => Escape::TextMateOnly,
            _ => Escape::Invalid,
        };
        emit((start + offset as u32..start + end as u32).into(), kind);
    }
}
