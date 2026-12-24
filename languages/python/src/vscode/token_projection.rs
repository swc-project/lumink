//! Apply AST refinements and lexical leaves to original parser tokens.

use super::{Projection, lexical, scopes};
use ruff_python_ast::token::{Token, TokenKind};
use ruff_text_size::{Ranged, TextRange, TextSize};

impl Projection<'_> {
    pub(super) fn lexical(&mut self) {
        let mut generator = false;
        for (i, &token) in self.index.tokens.iter().enumerate() {
            if token.range().is_empty() {
                continue;
            }
            let span = token.range();
            if token.kind() == TokenKind::For {
                generator = true;
            }
            if token.kind() == TokenKind::In && generator {
                self.leaf(span, scopes!("keyword.control.flow.python"));
                generator = false;
            }
            if let Some(&scopes) = self.leaves.get(&span) {
                self.layer(span, scopes);
                continue;
            }
            match token.kind() {
                TokenKind::String => self.string(span, self.docstrings.contains(&span)),
                TokenKind::Comment => self.comment(span),
                TokenKind::Int | TokenKind::Float | TokenKind::Complex => self.number(token),
                TokenKind::FStringStart | TokenKind::FStringMiddle | TokenKind::FStringEnd => {}
                TokenKind::Yield => {
                    let end = self
                        .index
                        .tokens
                        .get(i + 1)
                        .filter(|next| next.kind() == TokenKind::From)
                        .filter(|next| {
                            self.text(TextRange::new(span.end(), next.start()))
                                .bytes()
                                .all(|b| matches!(b, b' ' | b'\t'))
                        })
                        .map_or(span.end(), |next| next.start());
                    self.layer(
                        TextRange::new(span.start(), end),
                        scopes!("keyword.control.flow.python"),
                    );
                }
                TokenKind::Semi
                    if self.source[u32::from(token.end()) as usize..].starts_with(['\r', '\n'])
                        || token.end() == TextSize::of(self.source) =>
                {
                    self.layer(span, scopes!("invalid.deprecated.semicolon.python"));
                }
                _ => self.layer(span, lexical::classify(token.kind(), self.text(span))),
            }
        }
    }

    pub(super) fn number(&mut self, token: Token) {
        let text = self.text(token.range());
        let (scopes, prefixed) = match text.as_bytes() {
            [b'0', b'x' | b'X', ..] => (scopes!("constant.numeric.hex.python"), true),
            [b'0', b'o' | b'O', ..] => (scopes!("constant.numeric.oct.python"), true),
            [b'0', b'b' | b'B', ..] => (scopes!("constant.numeric.bin.python"), true),
            _ if text.contains(['.', 'e', 'E']) => {
                (scopes!("constant.numeric.float.python"), false)
            }
            _ => (scopes!("constant.numeric.dec.python"), false),
        };
        self.layer(token.range(), scopes);
        if prefixed {
            self.layer(
                TextRange::new(token.start(), token.start() + TextSize::new(2)),
                scopes!("storage.type.number.python"),
            );
        }
        if token.kind() == TokenKind::Complex {
            self.layer(
                TextRange::new(token.end() - TextSize::new(1), token.end()),
                scopes!("storage.type.imaginary.number.python"),
            );
        }
    }
}
