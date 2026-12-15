//! Assemble Python TextMate scopes from one recovering parse.

mod comments;
mod declarations;
mod expressions;
mod lexical;
mod strings;
mod token_projection;
mod tokens;
mod walk;

use lexical::Scopes;
use lumink_core::{ByteRange, InvalidOutput, VscodeSyntax, VscodeSyntaxBuilder};
use ruff_python_ast::{ModModule, token::Token, visitor::Visitor};
use ruff_text_size::{TextRange, TextSize};
use std::collections::{HashMap, HashSet};
use tokens::TokenIndex;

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
        plan: VscodeSyntaxBuilder::new(),
        leaves: HashMap::new(),
        projected: HashSet::new(),
        docstrings: HashSet::new(),
        fstring_context: None,
        format_depth: 0,
        inheritance: false,
    };
    projection
        .plan
        .push_layer((0..source.len() as u32).into(), &["source.python"]);
    if let Some(module) = module {
        projection.visit_body(&module.body);
    }
    projection.lexical();
    Collected {
        source,
        plan: projection.plan,
    }
}

pub(super) struct Collected<'a> {
    source: &'a str,
    plan: VscodeSyntaxBuilder,
}

impl Collected<'_> {
    pub(super) fn finish(self) -> Result<VscodeSyntax, InvalidOutput> {
        self.plan.finish(self.source)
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
    plan: VscodeSyntaxBuilder,
    leaves: HashMap<TextRange, Scopes>,
    projected: HashSet<TextRange>,
    docstrings: HashSet<TextRange>,
    fstring_context: Option<(bool, bool)>,
    format_depth: usize,
    inheritance: bool,
}

impl Projection<'_> {
    fn layer(&mut self, range: TextRange, scopes: Scopes) {
        self.plan.push_layer(bytes(range), scopes);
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
