//! Resolve only the names written in Go documentation links.

use lumink_parser_go::Token;
use lumink_parser_go::token::TokenKind;

use super::{Analysis, Classification, Kind, SymbolId, Type, TypeId};

// Only package and file declarations can be targets of documentation links.
const PACKAGE_SCOPE: usize = 0;
const FILE_SCOPE: usize = 1;

pub(super) struct Mark {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) classification: Classification,
}

impl Analysis<'_> {
    pub(super) fn doc_links(
        &self,
        source: &str,
        tokens: &[Token],
        underlying: &[TypeId],
        classifications: &[Classification],
    ) -> Vec<Mark> {
        let mut marks = Vec::new();
        let mut mark = |start, name: &str, symbol: SymbolId| {
            marks.push(Mark {
                start,
                end: start + name.len(),
                classification: classifications[symbol],
            });
        };
        // Walk all comments, including trailing field comments, in source order.
        for token in tokens {
            if token.kind != TokenKind::Comment {
                continue;
            }
            let text = lumink_parser_go::span_text(source, token.span);
            if directive(text).is_some() {
                continue;
            }
            for (offset, name) in links(text) {
                let start = token.span.start as usize + offset;
                if let Some((owner, member)) = name.split_once('.') {
                    let Some((parent, child)) = self.doc_member(owner, member, underlying) else {
                        continue;
                    };
                    mark(start, owner, parent);
                    mark(start + owner.len() + 1, member, child);
                } else if name.chars().next().is_some_and(char::is_uppercase)
                    && let Some(symbol) = self.bindings.in_scope(name, PACKAGE_SCOPE)
                {
                    mark(start, name, symbol);
                }
            }
        }
        marks
    }

    fn doc_member(
        &self,
        owner: &str,
        member: &str,
        underlying: &[TypeId],
    ) -> Option<(SymbolId, SymbolId)> {
        if let Some(id) = self.bindings.in_scope(owner, FILE_SCOPE)
            && let Type::Namespace(members) = &self.types[self.symbols[id].typ]
            && let Some(&item) = members.get(member)
        {
            return Some((id, item));
        }
        let id = self.bindings.in_scope(owner, PACKAGE_SCOPE)?;
        let symbol = &self.symbols[id];
        if symbol.kind != Kind::Type {
            return None;
        }
        let typ = symbol.typ;
        if let Some(&method) = self
            .methods
            .get(&typ)
            .and_then(|methods| methods.get(member))
        {
            return Some((id, method));
        }
        let fields = match &self.types[underlying[typ]] {
            Type::Struct(fields) | Type::Interface(fields) => fields,
            _ => return None,
        };
        Some((id, *fields.get(member)?))
    }
}

fn links(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut rest = text;
    std::iter::from_fn(move || {
        loop {
            let (_, after_open) = rest.split_once('[')?;
            let end = after_open.find([']', '\n'])?;
            rest = &after_open[end + 1..];
            if after_open.as_bytes()[end] == b'\n' || is_url_definition(rest) {
                continue;
            }
            let skip = usize::from(after_open.starts_with('*'));
            let start = text.len() - after_open.len() + skip;
            return Some((start, &after_open[skip..end]));
        }
    })
}

fn is_url_definition(rest: &str) -> bool {
    let Some(target) = rest.strip_prefix(':') else {
        return false;
    };
    // Bound the search to a scheme prefix, even on lines with many links.
    let target = target.trim_start_matches(|ch: char| ch != '\n' && ch.is_whitespace());
    [
        "file://",
        "ftp://",
        "gopher://",
        "http://",
        "https://",
        "mailto://",
        "nntp://",
    ]
    .iter()
    .any(|scheme| target.starts_with(scheme))
}

pub(super) fn directive(text: &str) -> Option<(&str, &str)> {
    let tail = text.strip_prefix("//go:")?.trim_end_matches('\r');
    let (directive, args) = tail.split_once(' ').unwrap_or((tail, ""));
    matches!(
        directive,
        "noescape"
            | "uintptrescapes"
            | "noinline"
            | "norace"
            | "nosplit"
            | "linkname"
            | "build"
            | "binary-only-package"
            | "embed"
    )
    .then_some((directive, args))
}
