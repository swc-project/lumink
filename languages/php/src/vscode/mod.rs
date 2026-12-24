//! Native CST contexts and lexer leaves for VS Code's PHP scope vocabulary.

use lumink_core::{ByteRange, InvalidOutput, VscodeSyntax};
use mago_database::file::FileId;
use mago_span::{HasSpan, Span};
use mago_syntax::{
    cst::Program,
    token::{Token, TokenKind},
    walker::Walker,
};
use scope_ids::{Builder, Scopes, scopes};
use std::cmp::Reverse;

mod builtins;
mod lexical;
mod regexp;
mod strings;
mod structure;

lumink_scope_macros::scope_catalog!(crate::vscode);

struct Layer {
    range: ByteRange,
    scopes: Scopes,
}

struct Collector<'source> {
    source: &'source str,
    layers: Vec<Layer>,
    pending: Vec<Layer>,
    leaves: Vec<Layer>,
    quotes: Vec<crate::strings::Quote>,
    exception_hint: Option<ByteRange>,
}

pub(super) fn collect<'source>(
    program: &Program<'_>,
    file: FileId,
    source: &'source str,
) -> Plan<'source> {
    let mut plan = Collector {
        source,
        layers: Vec::new(),
        pending: Vec::new(),
        leaves: Vec::new(),
        quotes: Vec::new(),
        exception_hint: None,
    };
    structure::Contexts.walk_program(program, &mut plan);
    plan.flush(u32::MAX);

    let mut output = Plan {
        source,
        contexts: plan.layers.into_iter().peekable(),
        layers: Vec::new(),
    };
    output
        .layers
        .push(((0..source.len() as u32).into(), scopes!("text.html.php")));
    // Parent and child can label the same token. Keep walk order for ties
    // so that the last matching scope wins.
    plan.leaves.sort_by_key(|leaf| leaf.range.start);
    output.project_tokens(file, &plan.leaves);
    output
}

impl Collector<'_> {
    // A CST node can describe a suffix before walking its prefix (e.g.
    // the arrow in factory()->method()). Nested prefixes finish first.
    fn after_prefix(&mut self, range: ByteRange, scopes: Scopes) {
        if !range.is_empty() {
            self.flush(range.start);
            self.pending.push(Layer { range, scopes });
        }
    }

    fn flush(&mut self, start: u32) {
        while let Some(layer) = self.pending.pop_if(|l| l.range.start <= start) {
            self.layers.push(layer);
        }
    }

    fn layer(&mut self, range: ByteRange, scopes: Scopes) {
        if range.start != range.end && !scopes.is_empty() {
            self.flush(range.start);
            self.layers.push(Layer { range, scopes });
        }
    }
    fn node(&mut self, node: &impl HasSpan, scopes: Scopes) {
        self.layer(range(node.span()), scopes);
    }
    fn name(&mut self, node: &impl HasSpan, scopes: Scopes) {
        self.leaves.push(Layer {
            range: range(node.span()),
            scopes,
        });
    }
}

pub(super) struct Plan<'source> {
    source: &'source str,
    contexts: std::iter::Peekable<std::vec::IntoIter<Layer>>,
    layers: Vec<(ByteRange, Scopes)>,
}

impl Plan<'_> {
    fn layer(&mut self, range: ByteRange, scopes: Scopes) {
        self.contexts_before(range);
        self.layers.push((range, scopes));
    }

    fn contexts_before(&mut self, range: ByteRange) {
        while let Some(layer) = self
            .contexts
            .next_if(|l| (l.range.start, Reverse(l.range.end)) <= (range.start, Reverse(range.end)))
        {
            self.layers.push((layer.range, layer.scopes));
        }
    }

    fn variable(&mut self, range: ByteRange, scopes: Scopes) {
        self.layer(range, scopes);
        if self.source.as_bytes().get(range.start as usize) == Some(&b'$') {
            self.layer(
                (range.start..range.start + 1).into(),
                scopes!("punctuation.definition.variable.php"),
            );
        }
    }

    fn project_tokens(&mut self, file: FileId, mut leaves: &[Layer]) {
        let mut open = None;
        for token in crate::collect::tokens(file, self.source) {
            let r = token_range(token);
            match token.kind {
                TokenKind::OpenTag | TokenKind::ShortOpenTag | TokenKind::EchoTag => {
                    open = Some(self.open_region(r));
                    continue;
                }
                TokenKind::CloseTag => {
                    if let Some((region, body)) = open.take() {
                        // The CST can span inline HTML. TextMate ends the active
                        // contexts at the closing tag and starts fresh on reentry.
                        self.contexts_before(r);
                        self.layers[region].0.end = r.end;
                        for (span, _) in &mut self.layers[body..] {
                            span.end = span.end.min(r.start);
                        }
                        self.layer(r, scopes!("punctuation.section.embedded.end.php"));
                        self.layer((r.start..r.start + 1).into(), scopes!("source.php"));
                    }
                    continue;
                }
                TokenKind::InlineText | TokenKind::Whitespace => continue,
                _ => {}
            }
            let mut binding = None;
            while let Some((leaf, rest)) = leaves.split_first()
                && leaf.range.start <= r.start
            {
                if leaf.range == r {
                    binding = Some(leaf.scopes);
                }
                leaves = rest;
            }
            if let Some(scopes) = binding {
                if matches!(
                    token.kind,
                    TokenKind::Variable | TokenKind::StringVariableName
                ) {
                    self.variable(r, scopes);
                } else if !scopes.is_empty() {
                    self.layer(r, scopes);
                }
                continue;
            }
            lexical::token(self, token);
        }
    }

    // The lexer owns PHP boundaries. Start both scopes at their actual
    // positions and shorten them in place if a closing tag arrives.
    fn open_region(&mut self, opening: ByteRange) -> (usize, usize) {
        let end = self.source.len() as u32;
        // TextMate checks only the first question mark on the opening line.
        let tail = &self.source[opening.end as usize..];
        let line = tail
            .find(['?', '\r', '\n'])
            .is_some_and(|offset| tail[offset..].starts_with("?>"));
        self.contexts_before((opening.start..end).into());
        let region = self.layers.len();
        self.layers.push((
            (opening.start..end).into(),
            if line {
                scopes!("meta.embedded.line.php")
            } else {
                scopes!("meta.embedded.block.php")
            },
        ));
        self.layers
            .push((opening, scopes!("punctuation.section.embedded.begin.php")));
        let body = self.layers.len();
        self.layers
            .push(((opening.end..end).into(), scopes!("source.php")));
        (region, body)
    }

    pub(super) fn finish(mut self) -> Result<VscodeSyntax, InvalidOutput> {
        self.layers
            .extend(self.contexts.map(|layer| (layer.range, layer.scopes)));
        self.layers
            .into_iter()
            .collect::<Builder>()
            .finish(self.source)
    }
}

fn range(span: Span) -> ByteRange {
    (span.start.offset..span.end.offset).into()
}

fn token_range(token: Token<'_>) -> ByteRange {
    (token.start.offset..token.start.offset + token.value.len() as u32).into()
}

fn name_layers(
    span: ByteRange,
    text: &[u8],
    terminal: Scopes,
    namespace: bool,
    mut layer: impl FnMut(ByteRange, Scopes),
) {
    let last = text
        .iter()
        .rposition(|&b| b == b'\\')
        .filter(|&i| namespace && (i > 0 || terminal == scopes!("support.class.php")));
    if let Some(index) = last {
        layer(
            (span.start..span.start + index as u32 + 1).into(),
            scopes!("support.other.namespace.php"),
        );
        if crate::collect::namespace_relative(text) {
            layer(
                (span.start..span.start + 9).into(),
                scopes!("variable.language.namespace.php"),
            );
        }
    } else {
        layer(span, terminal);
    }
    for (offset, &b) in text.iter().enumerate() {
        if b == b'\\' {
            let start = span.start + offset as u32;
            layer(
                (start..start + 1).into(),
                scopes!("punctuation.separator.inheritance.php"),
            );
        }
    }
    if let Some(index) = last
        && index + 1 < text.len()
    {
        layer((span.start + index as u32 + 1..span.end).into(), terminal);
    }
}
