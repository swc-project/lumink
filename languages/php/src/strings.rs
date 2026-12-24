use mago_database::file::FileId;
use mago_syntax::cst::{CompositeString, DocumentKind, LiteralStringKind};
use mago_syntax_core::input::Input;

#[derive(Clone, Copy)]
pub(super) enum Quote {
    None,
    Single,
    Double,
    Shell,
    Heredoc,
}

impl Quote {
    pub(super) fn literal(kind: LiteralStringKind) -> Self {
        match kind {
            LiteralStringKind::SingleQuoted => Self::Single,
            LiteralStringKind::DoubleQuoted => Self::Double,
        }
    }

    pub(super) fn composite(node: &CompositeString<'_>) -> Self {
        match node {
            CompositeString::Document(doc) => match doc.kind {
                DocumentKind::Heredoc => Self::Heredoc,
                DocumentKind::Nowdoc => Self::None,
            },
            CompositeString::Interpolated(_) => Self::Double,
            CompositeString::ShellExecute(_) => Self::Shell,
        }
    }
}

pub(super) enum Escape {
    Simple,
    Octal,
    Hex,
    Unicode,
}

pub(super) fn escapes(text: &[u8], quote: Quote, mut visit: impl FnMut(usize, usize, Escape)) {
    let quote = match quote {
        Quote::None => return,
        Quote::Heredoc => Quote::Double,
        other => other,
    };
    let mut scanner = Input::new(FileId::zero(), text);
    while scanner.consume_through(b'\\').last() == Some(&b'\\') {
        let start = scanner.current_offset() - 1;
        if let Some((len, kind)) = escape(&text[start..], quote) {
            scanner.skip(len - 1);
            visit(start, scanner.current_offset(), kind);
        } else {
            scanner.skip(1);
        }
    }
}

pub(super) fn escape(text: &[u8], quote: Quote) -> Option<(usize, Escape)> {
    let [b'\\', escaped, ..] = text else {
        return None;
    };
    let mut end = 2;
    let kind = match (quote, *escaped) {
        (Quote::Double, b'0'..=b'7') => {
            while end < 4 && matches!(text.get(end), Some(b'0'..=b'7')) {
                end += 1;
            }
            Escape::Octal
        }
        (Quote::Double, b'x') => {
            while end < 4 && text.get(end).is_some_and(u8::is_ascii_hexdigit) {
                end += 1;
            }
            if end == 2 {
                return None;
            }
            Escape::Hex
        }
        (Quote::Double, b'u') if text.get(end) == Some(&b'{') => {
            end += 1;
            while text.get(end).is_some_and(u8::is_ascii_hexdigit) {
                end += 1;
            }
            if end == 3 || text.get(end) != Some(&b'}') {
                return None;
            }
            end += 1;
            Escape::Unicode
        }
        (Quote::Single, b'\\' | b'\'')
        | (Quote::Shell, b'`')
        | (Quote::Double, b'\\' | b'"' | b'$' | b'n' | b'r' | b't' | b'e' | b'v' | b'f') => {
            Escape::Simple
        }
        _ => return None,
    };
    Some((end, kind))
}
