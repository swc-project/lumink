//! CST roles shared by the syntax and semantic projections.

use lumink_core::{
    Capture, CaptureId, InvalidOutput, Mode, SemanticToken, TokenStreams, TokenTypeId,
};
use taplo::syntax::{SyntaxKind, SyntaxToken};

use crate::vscode;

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
    let syntax = taplo::parser::parse(source).into_syntax();
    let zed = scopes.is_none() && mode != Mode::SemanticOnly;

    let mut output = Collector {
        source,
        zed,
        captures: Vec::new(),
        semantic: (mode != Mode::SyntaxOnly).then(|| SemanticProjection {
            comments: document_comments(source, &syntax),
            tokens: Vec::new(),
        }),
    };
    for element in syntax.descendants_with_tokens() {
        match element {
            taplo::syntax::SyntaxElement::Node(node) => {
                if let Some(scopes) = &mut scopes {
                    scopes.node(&node);
                }
            }
            taplo::syntax::SyntaxElement::Token(token) => {
                let role = TokenRole::new(&token);
                if let Some(scopes) = &mut scopes {
                    scopes.token(&token, role);
                }
                if zed || mode != Mode::SyntaxOnly {
                    output.token(&token, role);
                }
            }
        }
    }
    (
        output.captures,
        output.semantic.map_or_else(Vec::new, |s| s.tokens),
    )
}

fn is_header(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::TABLE_HEADER | SyntaxKind::TABLE_ARRAY_HEADER
    )
}

#[derive(Clone, Copy)]
pub(super) struct TokenRole {
    pub parent: Option<SyntaxKind>,
    pub key: bool,
    pub header: Option<SyntaxKind>,
}

impl TokenRole {
    fn new(token: &SyntaxToken) -> Self {
        let parent = token.parent();
        let parent_kind = parent.as_ref().map(|parent| parent.kind());
        let key = parent_kind == Some(SyntaxKind::KEY);
        let header = parent
            .filter(|_| key)
            .and_then(|key| key.parent())
            .map(|parent| parent.kind())
            .filter(|&kind| is_header(kind));
        Self {
            parent: parent_kind,
            key,
            header,
        }
    }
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
    fn capture(&mut self, range: std::ops::Range<u32>, kind: CaptureKind) {
        if self.zed && !range.is_empty() {
            self.captures.push(Capture {
                range,
                kind: CaptureId(kind as u32),
            });
        }
    }

    fn semantic(&mut self, range: std::ops::Range<u32>, kind: TokenKind) {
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

    fn token(&mut self, token: &SyntaxToken, role: TokenRole) {
        use SyntaxKind as K;
        let range = token_range(token);
        let parent_kind = role.parent;
        let key = role.key;
        let header = role.header.is_some();

        if token.kind() == K::COMMENT {
            self.capture(range.clone(), CaptureKind::Comment);
            if let Some(semantic) = &self.semantic {
                self.comment(token, range, semantic.comments);
            }
            return;
        }
        if key && !matches!(token.kind(), K::PERIOD | K::WHITESPACE | K::NEWLINE) {
            self.capture(range.clone(), CaptureKind::Property);
            // Taplo normalizes quoted key tokens to IDENT. Their delimiters
            // still distinguish basic quoted-key escapes from literal keys.
            if token.text().starts_with('"') {
                self.escapes(token, range.start);
            }
            self.semantic(
                range,
                if header {
                    TokenKind::Table
                } else {
                    TokenKind::Key
                },
            );
            return;
        }
        let (capture, semantic) = match token.kind() {
            K::IDENT | K::IDENT_WITH_GLOB => return,
            K::STRING | K::STRING_LITERAL | K::MULTI_LINE_STRING | K::MULTI_LINE_STRING_LITERAL => {
                self.capture(range.clone(), CaptureKind::String);
                if matches!(token.kind(), K::STRING | K::MULTI_LINE_STRING) {
                    self.escapes(token, range.start);
                }
                self.semantic(range, TokenKind::String);
                return;
            }
            K::INTEGER | K::INTEGER_BIN | K::INTEGER_HEX | K::INTEGER_OCT | K::FLOAT => {
                (CaptureKind::Number, Some(TokenKind::Number))
            }
            K::BOOL => (CaptureKind::Constant, Some(TokenKind::Boolean)),
            K::DATE_TIME_OFFSET => (CaptureKind::DateTime, Some(TokenKind::OffsetDateTime)),
            K::DATE_TIME_LOCAL => (CaptureKind::DateTime, Some(TokenKind::LocalDateTime)),
            K::DATE => (CaptureKind::DateTime, Some(TokenKind::LocalDate)),
            K::TIME => (CaptureKind::DateTime, Some(TokenKind::LocalTime)),
            K::EQ => (CaptureKind::Operator, Some(TokenKind::Operator)),
            K::PERIOD | K::COMMA => (CaptureKind::Delimiter, None),
            K::BRACKET_START | K::BRACKET_END if parent_kind.is_some_and(is_header) => {
                let Some(range) = header_bracket_range(token) else {
                    return;
                };
                self.capture(range.clone(), CaptureKind::Bracket);
                self.semantic(range, TokenKind::Operator);
                return;
            }
            K::BRACKET_START | K::BRACKET_END | K::BRACE_START | K::BRACE_END => {
                (CaptureKind::Bracket, None)
            }
            _ => return,
        };
        self.capture(range.clone(), capture);
        if let Some(kind) = semantic {
            self.semantic(range, kind);
        }
    }

    fn escapes(&mut self, token: &SyntaxToken, start: u32) {
        if !self.zed {
            return;
        }
        let mut chars = token.text().char_indices().peekable();
        while let Some((offset, character)) = chars.next() {
            if character != '\\' {
                continue;
            }
            let Some((_, escaped)) = chars.next() else {
                break;
            };
            let digits = match escaped {
                'u' => 4,
                'U' => 8,
                '"' | '\\' | 'b' | 'f' | 'n' | 'r' | 't' | '\n' => 0,
                '\r' if chars.next_if(|&(_, next)| next == '\n').is_some() => {
                    self.capture(
                        start + offset as u32..start + offset as u32 + 3,
                        CaptureKind::Escape,
                    );
                    continue;
                }
                _ => continue,
            };
            let mut end = offset + 2;
            for _ in 0..digits {
                let Some((index, digit)) = chars.next() else {
                    break;
                };
                if !digit.is_ascii_hexdigit() {
                    break;
                }
                end = index + 1;
            }
            if end == offset + 2 + digits {
                self.capture(
                    start + offset as u32..start + end as u32,
                    CaptureKind::Escape,
                );
            }
        }
    }

    fn comment(
        &mut self,
        token: &SyntaxToken,
        range: std::ops::Range<u32>,
        comments: DocumentComments,
    ) {
        let text = token.text();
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

fn token_range(token: &SyntaxToken) -> std::ops::Range<u32> {
    let range = token.text_range();
    range.start().into()..range.end().into()
}

// Taplo represents the two brackets in an array-of-tables header separately;
// Tombi and Zed each expose one double-bracket token. Group adjacent siblings
// locally, retaining a single forward pass through the concrete syntax tree.
fn header_bracket_range(token: &SyntaxToken) -> Option<std::ops::Range<u32>> {
    let mut range = token_range(token);
    if let Some(previous) = token
        .prev_sibling_or_token()
        .and_then(|element| element.into_token())
        && previous.kind() == token.kind()
        && token_range(&previous).end == range.start
    {
        return None;
    }
    if let Some(next) = token
        .next_sibling_or_token()
        .and_then(|element| element.into_token())
        && next.kind() == token.kind()
        && token_range(&next).start == range.end
    {
        range.end = token_range(&next).end;
    }
    Some(range)
}

#[derive(Clone, Copy)]
struct DocumentComments {
    end: u32,
    schema_start: Option<u32>,
}

// Only detached comments before the first item are document directives. Find
// their boundary and first schema together; the last comment group may still
// attach directly to the first key/table and must not supply a schema keyword.
fn document_comments(source: &str, syntax: &taplo::syntax::SyntaxNode) -> DocumentComments {
    let mut comments = DocumentComments {
        end: source.len() as u32,
        schema_start: None,
    };
    let mut boundary = 0;
    let mut line_breaks = 0;
    for token in syntax
        .descendants_with_tokens()
        .filter_map(|element| element.into_token())
    {
        match token.kind() {
            SyntaxKind::COMMENT => {
                line_breaks = 0;
                if comments.schema_start.is_none()
                    && token.text()[1..].trim_start().starts_with(":schema ")
                {
                    comments.schema_start = Some(token_range(&token).start);
                }
            }
            SyntaxKind::WHITESPACE => {}
            SyntaxKind::NEWLINE => {
                line_breaks += token.text().bytes().filter(|&byte| byte == b'\n').count();
                if line_breaks >= 2 {
                    boundary = token_range(&token).end;
                }
            }
            _ => {
                comments.end = boundary;
                break;
            }
        }
    }
    comments.schema_start = comments.schema_start.filter(|&start| start < comments.end);
    comments
}
