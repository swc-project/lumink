//! Parser events supply the enclosing scopes. Lexer ranges preserve the
//! original spelling of comments and literals.

mod lexical;
mod roles;

use crate::semantic::{Facts, Kind};
use lumink_core::{InvalidOutput, VscodeSyntax};
use lumink_parser_go::token::{Keyword, LitKind, Operator, TokenGroup};
use lumink_parser_go::{NameRole as Role, Token};

use roles::NameRole;
use scope_ids::{Builder, Scopes, scopes};

lumink_scope_macros::scope_catalog!(crate::vscode);

#[derive(Clone, Copy, PartialEq)]
enum LinePrefix {
    Empty,
    Branch,
    Other,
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

fn constant_key(facts: Option<&Facts>, id: usize, token: &Token, text: &str) -> bool {
    if let Some(facts) = facts {
        return facts.builtin(id) == Some(Kind::Variable);
    }
    matches!(
        token.structural_role,
        None | Some(Role::Variable | Role::Key)
    ) && matches!(text, "true" | "false" | "nil" | "iota")
}

pub(super) fn project(
    source: &str,
    tokens: Vec<Token>,
    facts: Option<Facts>,
) -> Result<VscodeSyntax, InvalidOutput> {
    let mut builder = Builder::default();
    builder.push_layer((0..source.len() as u32).into(), scopes!("source.go"));
    let mut import_group = false;
    let mut paren_depth = 0usize;
    let mut after_import = false;
    let mut line_prefix = LinePrefix::Empty;
    let mut line_cursor = 0;
    let mut address_chain_end = 0;
    for (id, token) in tokens.into_iter().enumerate() {
        let (start, end) = (token.span.start as usize, token.span.end as usize);
        if source[line_cursor..start].contains(['\r', '\n']) {
            line_prefix = LinePrefix::Empty;
        }
        line_cursor = end;
        let prefix = line_prefix;
        line_prefix = if prefix == LinePrefix::Empty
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
            TokenGroup::Comment => lexical::comment(&mut builder, range.start, text),
            TokenGroup::Literal(LitKind::String | LitKind::Rune) => {
                let import_string = token.role == Some(Role::Import);
                lexical::string(
                    &mut builder,
                    range.start,
                    text,
                    import_string,
                    token.recovered,
                );
            }
            TokenGroup::Literal(LitKind::Integer | LitKind::Float | LitKind::Imag) => {
                lexical::number(&mut builder, range.start, text);
            }
            TokenGroup::Literal(LitKind::Ident) => {
                let role = token.role.and_then(event_role);
                let scopes = match role {
                    Some(NameRole::Property)
                        if token.role == Some(Role::Key)
                            && constant_key(facts.as_ref(), id, &token, text) =>
                    {
                        lexical::identifier(text)
                    }
                    Some(NameRole::Label) => lexical::label(source, start, end, prefix),
                    Some(NameRole::Call) if token.role != Some(Role::Call) => {
                        NameRole::Call.scopes(text)
                    }
                    Some(NameRole::Call) if source[end..].starts_with(['(', '[']) => {
                        lexical::callee(text)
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
                builder.push_layer(range, scopes);
            }
            TokenGroup::Keyword(keyword) => {
                builder.push_layer(range, lexical::keyword(keyword));
                after_import = keyword == Keyword::Import;
                continue;
            }
            TokenGroup::Operator(Operator::ParenRight) if paren_depth == 0 => {}
            TokenGroup::Operator(operator) => {
                match operator {
                    Operator::ParenLeft => paren_depth += 1,
                    Operator::ParenRight => paren_depth -= 1,
                    _ => {}
                }
                let scopes = if after_import && operator == Operator::ParenLeft {
                    import_group = true;
                    scopes!("punctuation.definition.imports.begin.bracket.round.go")
                } else if import_group && operator == Operator::ParenRight {
                    import_group = false;
                    scopes!("punctuation.definition.imports.end.bracket.round.go")
                } else {
                    let operator_end = if matches!(operator, Operator::Star | Operator::And) {
                        if start >= address_chain_end {
                            let remaining = source[end..]
                                .bytes()
                                .take_while(|byte| matches!(byte, b'*' | b'&'))
                                .count();
                            address_chain_end = end + remaining;
                        }
                        address_chain_end
                    } else {
                        end
                    };
                    lexical::operator(operator, source, start, operator_end)
                };
                builder.push_layer(range, scopes);
            }
        }
        after_import = false;
    }

    drop(facts);
    builder.finish(source)
}
