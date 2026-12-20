//! Assemble Python TextMate scopes from one recovering parse.

mod comments;
mod declarations;
mod expressions;
mod lexical;
mod strings;
mod token_projection;
mod tokens;
mod walk;

use lumink_core::{ByteRange, InvalidOutput, VscodeSyntax};
use ruff_python_ast::{ModModule, token::Token, visitor::source_order::SourceOrderVisitor};
use ruff_text_size::{TextRange, TextSize};
use scope_ids::{Builder, Scopes, scopes};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use tokens::TokenIndex;

lumink_scope_macros::scope_catalog!(crate::vscode);

pub(super) fn collect<'a>(
    module: Option<&ModModule>,
    tokens: &[Token],
    source: &'a str,
) -> Collected<'a> {
    #[cfg(test)]
    crate::collect::syntax_started();
    let mut projection = Projection {
        source,
        index: TokenIndex::new(tokens),
        layers: Vec::new(),
        leaves: HashMap::new(),
        docstrings: HashSet::new(),
        fstring_context: None,
        format_depth: 0,
        inheritance: false,
    };
    projection
        .layers
        .push(((0..source.len() as u32).into(), scopes!("source.python")));
    if let Some(module) = module {
        projection.visit_body(&module.body);
    }
    let contexts = std::mem::take(&mut projection.layers);
    projection.lexical();
    Collected {
        source,
        contexts,
        tokens: projection.layers,
    }
}

pub(super) struct Collected<'a> {
    source: &'a str,
    contexts: Vec<(ByteRange, Scopes)>,
    tokens: Vec<(ByteRange, Scopes)>,
}

impl Collected<'_> {
    pub(super) fn finish(self) -> Result<VscodeSyntax, InvalidOutput> {
        let mut builder = Builder::new();
        let mut contexts = self.contexts.into_iter().peekable();
        for (range, scopes) in self.tokens {
            while let Some((context, names)) = contexts
                .next_if(|(r, _)| (r.start, Reverse(r.end)) <= (range.start, Reverse(range.end)))
            {
                builder.push_layer(context, names);
            }
            builder.push_layer(range, scopes);
        }
        for (range, scopes) in contexts {
            builder.push_layer(range, scopes);
        }
        builder.finish(self.source)
    }
}

fn bytes(range: TextRange) -> ByteRange {
    (u32::from(range.start())..u32::from(range.end())).into()
}

fn range(start: u32, end: u32) -> TextRange {
    TextRange::new(TextSize::new(start), TextSize::new(end))
}

struct Projection<'a> {
    source: &'a str,
    index: TokenIndex<'a>,
    layers: Vec<(ByteRange, Scopes)>,
    leaves: HashMap<TextRange, Scopes>,
    docstrings: HashSet<TextRange>,
    fstring_context: Option<(bool, bool)>,
    format_depth: usize,
    inheritance: bool,
}

impl Projection<'_> {
    fn layer(&mut self, range: TextRange, scopes: Scopes) {
        if !scopes.is_empty() && !range.is_empty() {
            self.layers.push((bytes(range), scopes));
        }
    }

    fn leaf(&mut self, range: TextRange, scopes: Scopes) {
        self.leaves.entry(range).or_insert(scopes);
    }

    fn text(&self, range: TextRange) -> &str {
        self.source
            .get(u32::from(range.start()) as usize..u32::from(range.end()) as usize)
            .unwrap_or("")
    }

    fn prefix(&self, start: TextSize) -> TextSize {
        let mut start = u32::from(start) as usize;
        while start > 0 && matches!(self.source.as_bytes()[start - 1], b' ' | b'\t') {
            start -= 1;
        }
        TextSize::new(start as u32)
    }
}
