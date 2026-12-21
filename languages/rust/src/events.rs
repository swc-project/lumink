//! Feed the locked rust-analyzer parser from a single rustc lexer cursor.
//! Only the parser selects contextual keywords, glued punctuation and node roles.

use lumink_core::ByteRange;
use ra_ap_parser::{Edition, Input, Step, SyntaxKind, TopEntryPoint};
use ra_ap_rustc_lexer::{DocStyle, FrontmatterAllowed, LiteralKind, TokenKind, tokenize};

use crate::collect::Sink;

// rust-analyzer handles script preambles separately from rustc's token stream.
// Keep its own handling of shebangs, fenced frontmatter and malformed fences.
pub(super) fn script(source: &str) -> bool {
    (source.starts_with("#!") && !source.starts_with("#!["))
        || source
            .trim_start_matches(ra_ap_parser::is_rust_whitespace)
            .starts_with("---")
}

#[derive(Clone, Copy)]
struct Lexeme {
    end: u32,
    kind: SyntaxKind,
}

fn lex(source: &str) -> (Input, Vec<Lexeme>) {
    let capacity = source.len() / 4;
    let mut input = Input::with_capacity(capacity);
    let mut tokens = Vec::with_capacity(capacity);
    let mut offset = 0;
    let mut joint = false;
    for token in tokenize(source, FrontmatterAllowed::No) {
        let end = offset + token.len;
        let text = &source[offset as usize..end as usize];
        let kind = syntax_kind(token.kind, text);
        tokens.push(Lexeme { end, kind });
        offset = end;

        // Match LexedStr::to_input, including its use of jointness as a
        // signal for splitting tuple fields lexed as a single float.
        if kind.is_trivia() {
            joint = false;
        } else if kind == SyntaxKind::IDENT {
            let contextual = SyntaxKind::from_contextual_keyword(text, Edition::CURRENT);
            input.push_ident(contextual.unwrap_or(kind), Edition::CURRENT);
        } else {
            if joint {
                input.was_joint();
            }
            input.push(kind, Edition::CURRENT);
            if kind != SyntaxKind::FLOAT_NUMBER {
                joint = true;
            } else if text.ends_with('.') {
                joint = false;
            } else {
                input.was_joint();
            }
        }
    }
    (input, tokens)
}

// Rust 2024 never needs to split a guarded prefix into pre-2024 tokens.
// Drop diagnostic payloads here. Literal escapes are handled during projection.
fn syntax_kind(token: TokenKind, text: &str) -> SyntaxKind {
    use SyntaxKind::*;
    use TokenKind as K;

    match token {
        K::LineComment { doc_style } | K::BlockComment { doc_style, .. } => match doc_style {
            None => COMMENT,
            Some(DocStyle::Inner) => INNER_DOC_COMMENT,
            Some(DocStyle::Outer) => OUTER_DOC_COMMENT,
        },
        K::Whitespace => WHITESPACE,
        K::Frontmatter { .. } => FRONTMATTER,
        K::Ident if text == "_" => UNDERSCORE,
        K::Ident => SyntaxKind::from_keyword(text, Edition::CURRENT).unwrap_or(IDENT),
        K::RawIdent | K::InvalidIdent | K::UnknownPrefix => IDENT,
        K::ForcedKeywordIdent if text == "k#_" => UNDERSCORE,
        K::ForcedKeywordIdent => SyntaxKind::from_any_keyword(&text[2..]).unwrap_or(ERROR),
        K::Lifetime { .. } | K::RawLifetime | K::UnknownPrefixLifetime => LIFETIME_IDENT,
        K::Literal { kind, .. } => match kind {
            LiteralKind::Int { .. } => INT_NUMBER,
            LiteralKind::Float { .. } => FLOAT_NUMBER,
            LiteralKind::Char { .. } => CHAR,
            LiteralKind::Byte { .. } => BYTE,
            LiteralKind::Str { .. } | LiteralKind::RawStr { .. } => STRING,
            LiteralKind::ByteStr { .. } | LiteralKind::RawByteStr { .. } => BYTE_STRING,
            LiteralKind::CStr { .. } | LiteralKind::RawCStr { .. } => C_STRING,
        },
        K::GuardedStrPrefix | K::Unknown => ERROR,
        K::Eof => EOF,
        // All remaining lexer kinds are single ASCII punctuation marks.
        _ => SyntaxKind::from_char(text.as_bytes()[0] as char).unwrap_or(ERROR),
    }
}

struct Cursor<'a> {
    remaining: &'a [Lexeme],
    start: u32,
}

impl Cursor<'_> {
    fn trivia(&mut self, sink: &mut impl Sink) {
        while let Some(&token) = self.remaining.first() {
            if !token.kind.is_trivia() {
                break;
            }
            sink.token(token.kind, (self.start..token.end).into());
            self.start = token.end;
            self.remaining = &self.remaining[1..];
        }
    }

    fn take(&mut self, count: usize) -> ByteRange {
        let (tokens, remaining) = self.remaining.split_at(count);
        self.remaining = remaining;
        let start = self.start;
        self.start = tokens[count - 1].end;
        (start..self.start).into()
    }
}

pub(super) fn walk(source: &str, sink: &mut impl Sink) {
    let (input, tokens) = lex(source);
    let output = TopEntryPoint::SourceFile.parse(&input);
    drop(input);
    sink.reserve(tokens.len());
    let mut cursor = Cursor {
        remaining: &tokens,
        start: 0,
    };
    let mut depth = 0;
    for step in output.iter() {
        match step {
            Step::Enter { kind } => {
                // Ownership of leading ordinary comments matters to a syntax
                // tree, but both projections only need them in source order.
                if depth != 0 {
                    cursor.trivia(sink);
                }
                sink.enter(kind);
                depth += 1;
            }
            Step::Token {
                kind,
                n_input_tokens,
            } => {
                cursor.trivia(sink);
                sink.token(kind, cursor.take(n_input_tokens as usize));
            }
            Step::Exit => {
                depth -= 1;
                if depth == 0 {
                    cursor.trivia(sink);
                }
                sink.exit();
            }
            Step::FloatSplit { ends_in_dot } => {
                cursor.trivia(sink);
                split_field(source, cursor.take(1), ends_in_dot, sink);
                depth -= if ends_in_dot { 1 } else { 2 };
            }
            Step::Error { .. } => {}
        }
    }
    debug_assert_eq!(depth, 0);
    debug_assert_eq!(cursor.start as usize, source.len());
}

// FloatSplit replaces one or two closing events. The parser has already
// opened the corresponding field expressions. Match its recovery for x.1e0.
fn split_field(source: &str, range: ByteRange, ends_in_dot: bool, sink: &mut impl Sink) {
    use SyntaxKind::{DOT, ERROR, FLOAT_NUMBER, INT_NUMBER, NAME_REF};
    let text = &source[range.start as usize..range.end as usize];
    if let Some(offset) = text.find('.') {
        let dot = range.start + offset as u32;
        sink.enter(NAME_REF);
        sink.token(INT_NUMBER, (range.start..dot).into());
        sink.exit();
        sink.exit();
        sink.token(DOT, (dot..dot + 1).into());
        if !ends_in_dot {
            sink.enter(NAME_REF);
            sink.token(INT_NUMBER, (dot + 1..range.end).into());
            sink.exit();
        }
    } else {
        sink.enter(ERROR);
        sink.token(FLOAT_NUMBER, range);
        sink.exit();
        sink.exit();
    }
    if !ends_in_dot {
        sink.exit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ra_ap_parser::LexedStr;

    #[test]
    fn fused_input_preserves_lexeme_boundaries_and_parser_steps() {
        let cases = [
            " \r\n\u{200e}//! a\n/** d */ /* /* e */ */ /*! f */ /// z\r\n",
            "#![cfg_attr(feature = \"x\", allow(unused))] fn 名<'r#gen>() {}",
            "macro_rules! m { ($x:expr) => { m!($x, 'a, r#gen, k#fn, k#_) } }",
            "async fn f() { a.0.1.2; a.0.await; a.1e0; x >>= 1; b > > = c; x..=y; }",
            "fn f() { let _: Vec<Vec<_>> = g::<Vec<_>>(); a /* gap */ :: b(); }",
            "; , . ( ) { } [ ] @ # ~ ? : $ = ! < > - & | + * / ^ % _",
            r###"fn f() { ("🐾", b"é", b'0', '字', br#"x"#, cr"y", c"\0", r##"f"##); }"###,
            r###"🦀 🙃name '1 'xyz# k#unknown ### #"foo"# word"x" "unfinished"###,
        ];
        let steps = |input: &Input| {
            let output = TopEntryPoint::SourceFile.parse(input);
            format!("{:?}", output.iter().collect::<Vec<_>>())
        };
        for source in cases {
            assert!(!script(source));
            let expected = LexedStr::new(Edition::CURRENT, source);
            let (input, tokens) = lex(source);
            assert_eq!(tokens.len(), expected.len(), "{source:?}");
            for (i, token) in tokens.iter().enumerate() {
                assert_eq!(token.kind, expected.kind(i), "{source:?} at {i}");
                assert_eq!(
                    token.end as usize,
                    expected.text_range(i).end,
                    "{source:?} at {i}"
                );
            }
            assert_eq!(
                steps(&input),
                steps(&expected.to_input(Edition::CURRENT)),
                "{source:?}"
            );
        }
    }
}
