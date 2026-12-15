use lumink_core::ByteRange;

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
        emit(start + offset as u32..start + end as u32, kind);
    }
}
