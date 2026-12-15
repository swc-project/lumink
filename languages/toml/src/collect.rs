//! Syntax captures and Tombi-compatible semantic tokens from one event stream.

use lumink_core::{
    ByteRange, Capture, CaptureId, InvalidOutput, Mode, SemanticToken, TokenStreams, TokenTypeId,
};
use toml_parser::{
    Source,
    decoder::Encoding,
    lexer::{Token, TokenKind as LexKind},
};

use crate::{
    syntax::{self, DateTimeKind, Escape, Kind},
    vscode,
};

macro_rules! vocabulary {
    ($kind:ident, $names:ident, {$($variant:ident => $name:literal),+ $(,)?}) => {
        #[repr(u32)]
        #[derive(Clone, Copy)]
        enum $kind { $($variant),+ }
        pub(super) const $names: &[&str] = &[$($name),+];
    };
}

vocabulary! { CaptureKind, CAPTURE_NAMES, {
    Property => "property",
    Constant => "constant",
    Comment => "comment",
    Number => "number",
    String => "string",
    Escape => "string.escape",
    DateTime => "string.special",
    Delimiter => "punctuation.delimiter",
    Operator => "operator",
    Bracket => "punctuation.bracket",
}}

// Tombi v1.10.0, crates/tombi-lsp/src/semantic_tokens/token_type.rs.
// The server declares no modifiers and sends all strings/comments by default.
vocabulary! { TokenKind, TOKEN_TYPES, {
    String => "string",
    Number => "number",
    Operator => "operator",
    Comment => "comment",
    Keyword => "keyword",
    Table => "table",
    Key => "key",
    Boolean => "boolean",
    OffsetDateTime => "offsetDateTime",
    LocalDateTime => "localDateTime",
    LocalDate => "localDate",
    LocalTime => "localTime",
}}

pub(super) fn collect(source: &str, mode: Mode) -> TokenStreams {
    let (captures, semantic) = analyze(source, mode, None);
    match mode {
        Mode::SyntaxOnly | Mode::Combined => TokenStreams::Zed { captures, semantic },
        Mode::SemanticOnly => TokenStreams::SemanticOnly { semantic },
    }
}

pub(super) fn collect_vscode(source: &str, mode: Mode) -> Result<TokenStreams, InvalidOutput> {
    let mut scopes = vscode::Collector::new(source);
    let (_, semantic) = analyze(source, mode, Some(&mut scopes));
    Ok(TokenStreams::Vscode {
        syntax: scopes.finish()?,
        semantic,
    })
}

fn analyze<'source>(
    source: &'source str,
    mode: Mode,
    mut scopes: Option<&mut vscode::Collector<'source>>,
) -> (Vec<Capture>, Vec<SemanticToken>) {
    let zed = scopes.is_none() && mode != Mode::SemanticOnly;
    let input = Source::new(source);
    let tokens = input.lex().into_vec();
    let mut output = Collector {
        source,
        zed,
        captures: Vec::new(),
        semantic: (mode != Mode::SyntaxOnly).then(|| SemanticProjection {
            comments: document_comments(source, &tokens),
            tokens: Vec::new(),
        }),
    };
    syntax::project(input, &tokens, |kind, range, text| {
        if let Some(scopes) = &mut scopes {
            scopes.token(kind, range.clone(), text);
        }
        if zed || mode != Mode::SyntaxOnly {
            output.token(kind, range, text);
        }
    });
    (
        output.captures,
        output.semantic.map_or_else(Vec::new, |s| s.tokens),
    )
}

struct Collector<'source> {
    source: &'source str,
    zed: bool,
    captures: Vec<Capture>,
    semantic: Option<SemanticProjection>,
}

struct SemanticProjection {
    comments: DocumentComments,
    tokens: Vec<SemanticToken>,
}

impl Collector<'_> {
    fn capture(&mut self, range: ByteRange, kind: CaptureKind) {
        if self.zed && !range.is_empty() {
            self.captures.push(Capture {
                range,
                kind: CaptureId(kind as u32),
            });
        }
    }

    fn semantic(&mut self, range: ByteRange, kind: TokenKind) {
        if let Some(semantic) = &mut self.semantic
            && !range.is_empty()
        {
            semantic.tokens.push(SemanticToken {
                range,
                kind: TokenTypeId(kind as u32),
                modifiers: 0,
            });
        }
    }

    fn token(&mut self, kind: Kind, range: ByteRange, text: &str) {
        use Kind as K;
        let (capture, semantic) = match kind {
            K::Comment => {
                self.capture(range.clone(), CaptureKind::Comment);
                if let Some(semantic) = &self.semantic {
                    self.comment(text, range, semantic.comments);
                }
                return;
            }
            K::Key(header) => {
                self.capture(range.clone(), CaptureKind::Property);
                if text.starts_with('"') {
                    self.escapes(text, range.start);
                }
                self.semantic(
                    range,
                    if header.is_some() {
                        TokenKind::Table
                    } else {
                        TokenKind::Key
                    },
                );
                return;
            }
            K::String(encoding) => {
                self.capture(range.clone(), CaptureKind::String);
                if matches!(encoding, Encoding::BasicString | Encoding::MlBasicString) {
                    self.escapes(text, range.start);
                }
                self.semantic(range, TokenKind::String);
                return;
            }
            K::Integer(_) | K::Float => (CaptureKind::Number, Some(TokenKind::Number)),
            K::Boolean => (CaptureKind::Constant, Some(TokenKind::Boolean)),
            K::DateTime if self.semantic.is_none() => (CaptureKind::DateTime, None),
            K::DateTime => {
                let kind = match syntax::date_time_kind(text) {
                    DateTimeKind::Date => TokenKind::LocalDate,
                    DateTimeKind::Time => TokenKind::LocalTime,
                    DateTimeKind::Local { .. } => TokenKind::LocalDateTime,
                    DateTimeKind::Offset => TokenKind::OffsetDateTime,
                };
                (CaptureKind::DateTime, Some(kind))
            }
            K::Equals => (CaptureKind::Operator, Some(TokenKind::Operator)),
            K::Dot | K::Comma => (CaptureKind::Delimiter, None),
            K::HeaderOpen(_) | K::HeaderClose(_) => {
                (CaptureKind::Bracket, Some(TokenKind::Operator))
            }
            K::ArrayOpen | K::ArrayClose | K::InlineTableOpen | K::InlineTableClose => {
                (CaptureKind::Bracket, None)
            }
            K::Newline => return,
        };
        self.capture(range.clone(), capture);
        if let Some(kind) = semantic {
            self.semantic(range, kind);
        }
    }

    fn escapes(&mut self, text: &str, start: u32) {
        if !self.zed {
            return;
        }
        syntax::escapes(text, start, |range, escape| {
            if matches!(escape, Escape::Valid) {
                self.capture(range, CaptureKind::Escape);
            }
        });
    }

    fn comment(&mut self, text: &str, range: ByteRange, comments: DocumentComments) {
        let content = text[1..].trim_start();
        let prefix = text.len() - content.len();
        let standalone = self.source[..range.start as usize]
            .rsplit_once('\n')
            .map_or(&self.source[..range.start as usize], |(_, line)| line)
            .trim()
            .is_empty();
        let keyword = if range.start < comments.end && content.starts_with(":tombi ") {
            Some(":tombi")
        } else if Some(range.start) == comments.schema_start {
            Some(":schema")
        } else if content.starts_with("tombi:") {
            Some("tombi:")
        } else if standalone && word_prefix(content, "region") {
            Some("region")
        } else if standalone && word_prefix(content, "endregion") {
            Some("endregion")
        } else {
            None
        };
        if let Some(keyword) = keyword {
            let keyword_start = range.start + prefix as u32;
            let keyword_end = keyword_start + keyword.len() as u32;
            self.semantic(range.start..keyword_start, TokenKind::Comment);
            self.semantic(keyword_start..keyword_end, TokenKind::Keyword);
            self.semantic(keyword_end..range.end, TokenKind::Comment);
        } else {
            self.semantic(range, TokenKind::Comment);
        }
    }
}

fn word_prefix(text: &str, word: &str) -> bool {
    text.strip_prefix(word)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
}

#[derive(Clone, Copy)]
struct DocumentComments {
    end: u32,
    schema_start: Option<u32>,
}

// Only detached comments before the first item are document directives. Find
// their boundary and first schema together; the last comment group may still
// attach directly to the first key/table and must not supply a schema keyword.
fn document_comments(source: &str, tokens: &[Token]) -> DocumentComments {
    let mut comments = DocumentComments {
        end: source.len() as u32,
        schema_start: None,
    };
    let mut boundary = 0;
    let mut line_breaks = 0;
    for token in tokens {
        let span = token.span();
        match token.kind() {
            LexKind::Comment => {
                line_breaks = 0;
                if comments.schema_start.is_none()
                    && source[span.start() + 1..span.end()]
                        .trim_start()
                        .starts_with(":schema ")
                {
                    comments.schema_start = Some(span.start() as u32);
                }
            }
            LexKind::Whitespace => {}
            LexKind::Newline => {
                line_breaks += usize::from(source.as_bytes()[span.end() - 1] == b'\n');
                if line_breaks >= 2 {
                    boundary = span.end() as u32;
                }
            }
            LexKind::Eof => break,
            _ => {
                comments.end = boundary;
                break;
            }
        }
    }
    comments.schema_start = comments.schema_start.filter(|&start| start < comments.end);
    comments
}
