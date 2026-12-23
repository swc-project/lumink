//! Parser events supply the enclosing scopes. Lexer ranges preserve the
//! original spelling of comments and literals.

mod lexical;
mod roles;

use lumink_core::{InvalidOutput, VscodeSyntax};
use lumink_parser_go::token::{Keyword, LitKind, Operator, TokenGroup};
use lumink_parser_go::{NameRole as Role, Token};

use roles::NameRole;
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
    builder: Builder,
    import_group: bool,
    paren_depth: usize,
    after_import: bool,
    line_prefix: LinePrefix,
    line_cursor: usize,
    address_chain_end: usize,
}

fn event_role(role: Role) -> Option<NameRole> {
    Some(match role {
        Role::Package => NameRole::Package,
        Role::Import | Role::BlankImport => NameRole::Import,
        Role::Type | Role::TypeDefinition | Role::Qualifier => NameRole::Type,
        Role::TypeParameter | Role::Parameter => NameRole::Parameter,
        Role::Receiver => NameRole::Receiver,
        Role::Constant => NameRole::Constant,
        Role::Assignment => NameRole::Assignment,
        Role::Function | Role::Method => NameRole::Function,
        Role::InterfaceMethod | Role::Call | Role::MethodCall => NameRole::Call,
        Role::Field | Role::Key => NameRole::Property,
        Role::Label => NameRole::Label,
        Role::Variable | Role::Property => return None,
    })
}

impl Projection {
    pub(super) fn begin_tokens(&mut self, source: &str) {
        self.builder
            .push_layer((0..source.len() as u32).into(), scopes!("source.go"));
    }

    pub(super) fn token(&mut self, source: &str, token: &Token) {
        let (start, end) = (token.span.start as usize, token.span.end as usize);
        if source[self.line_cursor..start].contains(['\r', '\n']) {
            self.line_prefix = LinePrefix::Empty;
        }
        self.line_cursor = end;
        let prefix = self.line_prefix;
        self.line_prefix = if prefix == LinePrefix::Empty
            && matches!(
                token.kind.group(),
                TokenGroup::Keyword(Keyword::Break | Keyword::Goto | Keyword::Continue)
            ) {
            LinePrefix::Branch
        } else {
            LinePrefix::Other
        };
        let text = &source[start..end];
        let mut range = token.span;
        match token.kind.group() {
            TokenGroup::Invalid => {}
            TokenGroup::Comment => lexical::comment(&mut self.builder, range.start, text),
            TokenGroup::Literal(LitKind::String | LitKind::Rune) => {
                let import_string = token.role == Some(Role::Import);
                lexical::string(
                    &mut self.builder,
                    range.start,
                    text,
                    import_string,
                    token.recovered,
                );
            }
            TokenGroup::Literal(LitKind::Integer | LitKind::Float | LitKind::Imag) => {
                lexical::number(&mut self.builder, range.start, text);
            }
            TokenGroup::Literal(LitKind::Ident) => {
                let role = token.role.and_then(event_role);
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
            TokenGroup::Keyword(keyword) => {
                self.builder.push_layer(range, lexical::keyword(keyword));
                self.after_import = keyword == Keyword::Import;
                return;
            }
            TokenGroup::Operator(Operator::ParenRight) if self.paren_depth == 0 => {}
            TokenGroup::Operator(operator) => {
                match operator {
                    Operator::ParenLeft => self.paren_depth += 1,
                    Operator::ParenRight => self.paren_depth -= 1,
                    _ => {}
                }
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
        self.builder.finish(source)
    }
}
