//! Extract tag fields without treating the prose that follows them as PHP.

use lumink_core::{ByteRange, SyntaxMode};
use mago_database::file::FileId;
use mago_syntax_core::input::Input;

#[derive(Clone, Copy)]
pub(super) struct Field<'a> {
    start: u32,
    pub(super) text: &'a [u8],
}

impl<'a> Field<'a> {
    pub(super) fn range(self) -> ByteRange {
        (self.start..self.start + self.text.len() as u32).into()
    }

    fn take(&mut self, len: usize) -> Self {
        let (text, tail) = self.text.split_at(len);
        let start = self.start;
        self.start += len as u32;
        self.text = tail;
        Self { start, text }
    }

    fn trim(&mut self) {
        self.take(
            self.text
                .iter()
                .take_while(|&&b| matches!(b, b' ' | b'\t' | b'\x0c'))
                .count(),
        );
    }

    pub(super) fn is_name(self) -> bool {
        matches!(
            self.text,
            [b'a'..=b'z' | b'A'..=b'Z' | b'\\' | b'_' | 0x80.., ..]
        )
    }

    pub(super) fn variable(mut self) -> Option<ByteRange> {
        self.trim();
        let text = self.text.strip_prefix(b"...").unwrap_or(self.text);
        let name = text.strip_prefix(b"$")?;
        let len = name.iter().take_while(|&&b| identifier(b)).count();
        let start = self.start + (self.text.len() - text.len()) as u32;
        (len > 0).then(|| (start..start + 1 + len as u32).into())
    }
}

fn quoted_len(text: &[u8]) -> usize {
    let mut offset = 1;
    while let Some(&b) = text.get(offset) {
        if b == text[0] {
            return offset + 1;
        }
        if matches!(b, b'\r' | b'\n') {
            return offset;
        }
        if b == b'\\' && !matches!(text.get(offset + 1), Some(b'\r' | b'\n')) {
            offset += 1;
        }
        offset += 1;
    }
    text.len()
}

const IDENTIFIER: u8 = 1;
const NAME: u8 = 2;
const EXTENDED_NAME: u8 = 4;
const TAG: u8 = 8;

const CHARS: [u8; 256] = {
    let mut table = [0; 256];
    let mut i = 0;
    while i < table.len() {
        let b = i as u8;
        table[i] = match b {
            b'\\' => NAME | EXTENDED_NAME,
            b'-' => EXTENDED_NAME | TAG,
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | 0x80.. => {
                IDENTIFIER | NAME | EXTENDED_NAME | TAG
            }
            _ => 0,
        };
        i += 1;
    }
    table
};

pub(super) fn identifier(byte: u8) -> bool {
    CHARS[byte as usize] & IDENTIFIER != 0
}

pub(super) struct Tag<'a> {
    pub(super) name: Field<'a>,
    pub(super) tail: Field<'a>,
    pub(super) typed: bool,
}

impl<'a> Tag<'a> {
    pub(super) fn visit_type(
        &mut self,
        mode: SyntaxMode,
        mut visit: impl FnMut(Field<'a>, &'a [u8]),
    ) {
        if !self.typed {
            return;
        }
        let extended = mode == SyntaxMode::Zed;
        let field = &mut self.tail;
        let name_class = if extended { EXTENDED_NAME } else { NAME };
        // TextMate protects whitespace only in parentheses. Zed also recognizes
        // generic arguments, array shapes and callable return types.
        let mut depth = 0_usize;
        let mut colon = false;
        while let Some(&first) = field.text.first() {
            if CHARS[first as usize] & NAME != 0 {
                let len = 1 + field.text[1..]
                    .iter()
                    .take_while(|&&b| CHARS[b as usize] & name_class != 0)
                    .count();
                visit(field.take(len), field.text);
                colon = false;
                continue;
            }
            if matches!(first, b'\r' | b'\n') || depth == 0 && !colon && first.is_ascii_whitespace()
            {
                break;
            }
            if extended && matches!(first, b'\'' | b'"') {
                field.take(quoted_len(field.text));
                continue;
            }
            let len = match first {
                b'(' => {
                    depth += 1;
                    1
                }
                b')' => {
                    depth = depth.saturating_sub(1);
                    1
                }
                b'<' | b'{' if extended => {
                    depth += 1;
                    1
                }
                b'>' | b'}' if extended => {
                    depth = depth.saturating_sub(1);
                    1
                }
                b'[' if field.text.get(1) == Some(&b']') => 2,
                b'$' if extended => {
                    1 + field.text[1..]
                        .iter()
                        .take_while(|&&b| identifier(b))
                        .count()
                }
                _ => 1,
            };
            colon =
                extended && (first == b':' || colon && depth == 0 && first.is_ascii_whitespace());
            let token = field.take(len);
            if !extended || first == b'$' {
                visit(token, field.text);
            }
        }
    }
}

fn tag_prefix(mut prefix: &[u8]) -> bool {
    let mut marker = false;
    while let Some((&last, rest)) = prefix.split_last() {
        prefix = match last {
            b' ' | b'\t' | b'\x0c' => rest,
            b'\r' | b'\n' => return true,
            b'*' if !marker => {
                marker = true;
                rest.strip_suffix(b"/*").unwrap_or(rest)
            }
            _ => return false,
        };
    }
    true
}

pub(super) fn visit_tags(
    start: u32,
    text: &[u8],
    mode: SyntaxMode,
    mut visit: impl FnMut(Tag<'_>),
) {
    let text = text.strip_suffix(b"*/").unwrap_or(text);
    let mut scanner = Input::new(FileId::zero(), text);
    while scanner.consume_through(b'@').last() == Some(&b'@') {
        let offset = scanner.current_offset() - 1;
        if !tag_prefix(&text[..offset]) {
            continue;
        }
        let mut field = Field {
            start: start + offset as u32,
            text: &text[offset..],
        };
        let head = &field.text[1..];
        let len = head
            .iter()
            .take_while(|&&b| CHARS[b as usize] & TAG != 0)
            .count();
        let name = field.take(1 + len);
        let typed = match name.text {
            b"@global" | b"@param" | b"@property" | b"@property-read" | b"@property-write"
            | b"@return" | b"@throws" | b"@var" => true,
            b"@template"
            | b"@phpstan-assert"
            | b"@phpstan-assert-if-true"
            | b"@phpstan-assert-if-false"
                if mode == SyntaxMode::Zed =>
            {
                true
            }
            b"@api" | b"@abstract" | b"@author" | b"@category" | b"@copyright" | b"@example"
            | b"@inheritDoc" | b"@inheritdoc" | b"@internal" | b"@license" | b"@link"
            | b"@method" | b"@package" | b"@see" | b"@since" | b"@source" | b"@static"
            | b"@subpackage" | b"@todo" | b"@version" | b"@uses" | b"@deprecated" | b"@final"
            | b"@ignore" => false,
            _ => continue,
        };
        field.trim();
        let typed = typed
            && field.text.first().is_some_and(|&b| {
                identifier(b)
                    || matches!(b, b'?' | b'\\' | b'(')
                    || mode == SyntaxMode::Zed && b == b'='
            });
        visit(Tag {
            name,
            tail: field,
            typed,
        });
    }
}
