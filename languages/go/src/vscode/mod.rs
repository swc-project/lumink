//! Parser contexts and lexical leaves for the bundled VS Code Go scopes.
//!
//! The native AST identifies declarations, types, parameters and expressions.
//! Original lexer ranges preserve comments, whitespace and literal spelling.
//! No TextMate grammar is interpreted or loaded during highlighting.

mod lexical;
mod roles;

use gosyn::TokenSpan;
use gosyn::ast::File;
use gosyn::token::{Keyword, LitKind, Operator, TokenKind};
use lumink_core::{ByteRange, InvalidOutput, VscodeSyntax};

use roles::{NameRole, Roles};
use scope_ids::{Builder, Scopes, scopes};

lumink_scope_macros::scope_catalog!(crate::vscode);

#[derive(Clone, Copy, Default, PartialEq)]
enum LinePrefix {
    #[default]
    Empty,
    Branch,
    Other,
}

#[derive(Default)]
pub(super) struct Projection {
    roles: Roles,
    builder: Builder,
    import_group: bool,
    after_import: bool,
    line_prefix: LinePrefix,
    line_cursor: usize,
    address_chain_end: usize,
}

impl Projection {
    pub(super) fn collect(file: &File) -> Self {
        Self {
            roles: Roles::collect(file),
            ..Self::default()
        }
    }

    pub(super) fn begin_tokens(&mut self, source: &str) {
        self.builder
            .push_layer((0..source.len() as u32).into(), scopes!("source.go"));
    }

    pub(super) fn token(&mut self, source: &str, token: &TokenSpan) {
        let (start, end) = (token.byte_start, token.byte_end);
        if source[self.line_cursor..start].contains(['\r', '\n']) {
            self.line_prefix = LinePrefix::Empty;
        }
        self.line_cursor = end;
        let prefix = self.line_prefix;
        self.line_prefix = if prefix == LinePrefix::Empty
            && matches!(
                token.kind,
                TokenKind::Keyword(Keyword::Break | Keyword::Goto | Keyword::Continue)
            ) {
            LinePrefix::Branch
        } else {
            LinePrefix::Other
        };
        let text = &source[start..end];
        let mut range = ByteRange {
            start: start as u32,
            end: end as u32,
        };
        match token.kind {
            TokenKind::Comment => lexical::comment(&mut self.builder, range.start, text),
            TokenKind::Literal(LitKind::String | LitKind::Char) => {
                let import_string =
                    matches!(self.roles.names.get(&token.start), Some(NameRole::Import));
                lexical::string(&mut self.builder, range.start, text, import_string);
            }
            TokenKind::Literal(LitKind::Integer | LitKind::Float | LitKind::Imag) => {
                lexical::number(&mut self.builder, range.start, text);
            }
            TokenKind::Literal(LitKind::Ident) => {
                let role = self.roles.names.get(&token.start).copied();
                let scopes = match role {
                    Some(NameRole::Label) => lexical::label(source, start, end, prefix),
                    Some(NameRole::Call) if source[end..].starts_with(['(', '[']) => {
                        lexical::callee(text, &source[..start])
                    }
                    Some(NameRole::Call) | None => lexical::identifier(text),
                    Some(role) => role.scopes(text),
                };
                if matches!(role, Some(NameRole::Receiver)) {
                    range.end += source[end..]
                        .bytes()
                        .take_while(u8::is_ascii_whitespace)
                        .count() as u32;
                }
                self.builder.push_layer(range, scopes);
            }
            TokenKind::Keyword(keyword) => {
                self.builder.push_layer(range, lexical::keyword(keyword));
                self.after_import = keyword == Keyword::Import;
                return;
            }
            TokenKind::Operator(operator) => {
                let scopes = if self.after_import && operator == Operator::ParenLeft {
                    self.import_group = true;
                    scopes!("punctuation.definition.imports.begin.bracket.round.go")
                } else if self.import_group && operator == Operator::ParenRight {
                    self.import_group = false;
                    scopes!("punctuation.definition.imports.end.bracket.round.go")
                } else {
                    let operator_end = if matches!(operator, Operator::Star | Operator::And) {
                        if start >= self.address_chain_end {
                            let remaining = source[end..]
                                .bytes()
                                .take_while(|byte| matches!(byte, b'*' | b'&'))
                                .count();
                            self.address_chain_end = end + remaining;
                        }
                        self.address_chain_end
                    } else {
                        end
                    };
                    lexical::operator(operator, source, start, operator_end)
                };
                self.builder.push_layer(range, scopes);
            }
        }
        self.after_import = false;
    }

    pub(super) fn finish(self, source: &str) -> Result<VscodeSyntax, InvalidOutput> {
        drop(self.roles);
        self.builder.finish(source)
    }
}
