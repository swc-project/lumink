//! Declaration headers, parameter lists, and import contexts.

use super::{Projection, Scopes, bytes, lexical, range, scopes};
use ruff_python_ast::Parameters;
use ruff_python_ast::token::{Token, TokenKind};
use ruff_text_size::{Ranged, TextRange, TextSize};

impl Projection<'_> {
    pub(super) fn header_colon(&self, after: TextSize, end: TextSize) -> Option<Token> {
        self.index
            .top_level(TextRange::new(after, end))
            .find(|token| token.kind() == TokenKind::Colon)
    }

    pub(super) fn declaration_start(&self, name: TextSize, asynchronous: bool) -> TextSize {
        let keyword = self.index.before(name).map_or(name, |token| token.start());
        let start = if asynchronous {
            self.index
                .before(keyword)
                .map_or(keyword, |token| token.start())
        } else {
            keyword
        };
        self.prefix(start)
    }

    pub(super) fn parameters(&mut self, parameters: &Parameters, lambda: bool) {
        let span = parameters.range();
        let open = !lambda && self.text(span).starts_with('(');
        let closed = open && self.index.closing(span, TokenKind::Rpar).is_some();
        if !lambda {
            self.layer(span, scopes!("meta.function.parameters.python"));
            if open {
                self.leaf(
                    range(u32::from(span.start()), u32::from(span.start()) + 1),
                    scopes!("punctuation.definition.parameters.begin.python"),
                );
            }
            if closed {
                self.leaf(
                    range(u32::from(span.end()) - 1, u32::from(span.end())),
                    scopes!("punctuation.definition.parameters.end.python"),
                );
            }
        }
        for parameter in parameters.iter() {
            let name = parameter.name();
            let special = parameter.annotation().is_none() && parameter.default().is_none();
            let scopes: Scopes = match name.as_str() {
                "self" if special && !lambda => scopes!(
                    "variable.parameter.function.language.python",
                    "variable.parameter.function.language.special.self.python"
                ),
                "cls" if special && !lambda => scopes!(
                    "variable.parameter.function.language.python",
                    "variable.parameter.function.language.special.cls.python"
                ),
                _ => scopes!("variable.parameter.function.language.python"),
            };
            self.leaf(name.range(), scopes);
            if parameter.annotation().is_some()
                && let Some(colon) = self.index.after(name.end())
                && colon.kind() == TokenKind::Colon
            {
                self.leaf(
                    colon.range(),
                    scopes!("punctuation.separator.annotation.python"),
                );
                if let Some(default) = parameter.default()
                    && let Some(equal) = self.index.before(default.start())
                {
                    self.leaf(equal.range(), scopes!("keyword.operator.assignment.python"));
                }
            } else if let Some(default) = parameter.default()
                && let Some(equal) = self.index.before(default.start())
            {
                self.leaf(equal.range(), scopes!("keyword.operator.python"));
            }
            let end = parameter.default().map_or_else(
                || parameter.annotation().map_or(name.end(), Ranged::end),
                Ranged::end,
            );
            if let Some(comma) = self.index.after(end)
                && comma.kind() == TokenKind::Comma
            {
                self.leaf(
                    comma.range(),
                    scopes!("punctuation.separator.parameters.python"),
                );
            }
        }
        let start = span.start() + TextSize::new(u32::from(open));
        let end = span.end() - TextSize::new(u32::from(closed));
        let interior = TextRange::new(start.min(end), end);
        for token in self.index.top_level(interior) {
            let scopes = match token.kind() {
                TokenKind::Slash => scopes!("keyword.operator.positional.parameter.python"),
                TokenKind::Star | TokenKind::DoubleStar => {
                    scopes!("keyword.operator.unpacking.parameter.python")
                }
                TokenKind::Comma => scopes!(),
                _ => continue,
            };
            self.leaves.entry(token.range()).or_insert(scopes);
        }
    }

    pub(super) fn import_members(&mut self, span: TextRange) {
        let mut tokens = self.index.top_level(span);
        let Some(mut previous) = tokens.next() else {
            return;
        };
        for token in tokens {
            if previous.kind() == TokenKind::Dot && token.kind() == TokenKind::Identifier {
                self.layers.push((
                    bytes(TextRange::new(previous.start(), token.end())),
                    scopes!("meta.member.access.python"),
                ));
                let scopes = lexical::member(self.text(token.range()));
                self.leaves.entry(token.range()).or_insert(scopes);
            }
            previous = token;
        }
    }
}
