use std::fmt;

use crate::{SemanticToken, TokenizedDocument};

/// Code units used for columns and lengths in the client's LSP session.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PositionEncoding {
    Utf8,
    #[default]
    Utf16,
    Utf32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EncodeError {
    /// A relative line, column, length, or modifier mask exceeds an LSP uinteger.
    IntegerOutOfRange,
    /// The token type index exceeds the range allowed by LSP.
    TokenTypeOutOfRange,
}

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::IntegerOutOfRange => "semantic token exceeds the LSP uinteger range",
            Self::TokenTypeOutOfRange => "semantic token type exceeds the LSP token type range",
        })
    }
}

impl std::error::Error for EncodeError {}

/// Encode the semantic stream as LSP `SemanticTokens.data` using the
/// document's legend. Multiline tokens produce a record for each nonempty
/// line fragment. Overlapping tokens keep separate records.
pub fn encode_semantic_tokens(
    document: &TokenizedDocument<'_>,
    encoding: PositionEncoding,
) -> Result<Vec<u32>, EncodeError> {
    let tokens = document.semantic_tokens();
    let end = tokens
        .iter()
        .map(|token| token.range.end)
        .max()
        .unwrap_or(0);
    let source = &document.source()[..end as usize];
    let mut encoder = Encoder {
        data: Vec::with_capacity(tokens.len() * 5),
        previous_start: (0, 0),
    };
    let mut pending = tokens;
    let mut continued: Vec<&SemanticToken> = Vec::new();
    let mut columns = Vec::new();
    let mut line_start = 0;
    let mut line = 0;

    while line_start < source.len() {
        let tail = &source[line_start..];
        let text = &tail[..tail.find(['\r', '\n']).unwrap_or(tail.len())];
        let line_end = line_start + text.len();
        let ending = &source[line_end..];
        let next_line = line_end
            + if ending.starts_with("\r\n") {
                2
            } else {
                usize::from(!ending.is_empty())
            };

        // Defer empty lines. A range spanning many blank lines pays only for
        // the fragments it actually emits.
        if !text.is_empty() {
            let count = pending
                .iter()
                .take_while(|t| (t.range.start as usize) < line_end)
                .count();
            let (starting, rest) = pending.split_at(count);
            pending = rest;
            if !starting.is_empty() || !continued.is_empty() {
                let index = line_columns(text, encoding, &mut columns);
                let column = |byte: usize| {
                    let offset = byte - line_start;
                    index.map_or(offset as u32, |columns| columns[offset])
                };
                for token in continued.iter().copied().chain(starting) {
                    let start = (token.range.start as usize).max(line_start);
                    let stop = (token.range.end as usize).min(line_end);
                    if start < stop {
                        encoder.push(line, column(start), column(stop), token)?;
                    }
                }
                continued.retain(|token| token.range.end as usize > next_line);
                continued.extend(
                    starting
                        .iter()
                        .filter(|token| token.range.end as usize > next_line),
                );
            }
        }
        line_start = next_line;
        line += 1;
    }
    Ok(encoder.data)
}

// UTF-8 and ASCII columns are byte offsets. For a non-ASCII line, build its
// other coordinates once so nested ranges can access both endpoints directly.
fn line_columns<'a>(
    text: &str,
    encoding: PositionEncoding,
    buffer: &'a mut Vec<u32>,
) -> Option<&'a [u32]> {
    if encoding == PositionEncoding::Utf8 || text.is_ascii() {
        return None;
    }
    buffer.resize(text.len() + 1, 0);
    let mut column = 0;
    for (byte, ch) in text.char_indices() {
        buffer[byte] = column;
        column += if encoding == PositionEncoding::Utf16 {
            ch.len_utf16() as u32
        } else {
            1
        };
    }
    buffer[text.len()] = column;
    Some(buffer)
}

struct Encoder {
    data: Vec<u32>,
    previous_start: (u32, u32),
}

impl Encoder {
    fn push(
        &mut self,
        line: u32,
        start: u32,
        end: u32,
        token: &SemanticToken,
    ) -> Result<(), EncodeError> {
        let delta_line = line - self.previous_start.0;
        let delta_start = if delta_line == 0 {
            start - self.previous_start.1
        } else {
            start
        };
        let record = [
            delta_line,
            delta_start,
            end - start,
            token.kind.0,
            token.modifiers,
        ];
        if token.kind.0 > u32::from(u16::MAX) {
            return Err(EncodeError::TokenTypeOutOfRange);
        }
        if record.iter().any(|&field| field > i32::MAX as u32) {
            return Err(EncodeError::IntegerOutOfRange);
        }
        self.data.extend_from_slice(&record);
        self.previous_start = (line, start);
        Ok(())
    }
}
