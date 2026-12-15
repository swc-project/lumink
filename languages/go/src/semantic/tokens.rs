//! Project declaration facts and source fragments into the server token legend.

use gosyn::TokenSpan;
use gosyn::token::{LitKind, Operator, TokenKind};
use lumink_core::{SemanticToken, TokenTypeId};

use super::{Classification, Facts, Kind, StringRole, TokenFacts, docs};

const DEFAULT_LIBRARY: u32 = 1 << 2;

pub(crate) struct Projection<'a> {
    source: &'a str,
    facts: Option<&'a Facts>,
    doc_links: &'a [docs::Mark],
    output: Vec<SemanticToken>,
}

impl<'a> Projection<'a> {
    pub(crate) fn new(source: &'a str, facts: Option<&'a Facts>) -> Self {
        Self {
            source,
            facts,
            doc_links: facts.map_or(&[], |facts| &facts.doc_links),
            output: Vec::new(),
        }
    }

    #[inline(always)]
    pub(crate) fn token(&mut self, token: &TokenSpan, facts: TokenFacts<'_>) {
        let (start, end) = (token.byte_start, token.byte_end);
        match token.kind {
            TokenKind::Literal(LitKind::Ident) => {
                if let Some(mark) = facts.name {
                    push_classification(&mut self.output, start, end, mark);
                } else if self.facts.is_none() {
                    push(&mut self.output, start, end, Kind::Variable as u32, 0);
                }
            }
            TokenKind::Keyword(_) => push(&mut self.output, start, end, 9, 0),
            TokenKind::Literal(LitKind::String) => self.string(start, end, facts.string),
            TokenKind::Literal(_) => push(&mut self.output, start, end, 12, 0),
            TokenKind::Comment => self.comment(start, end),
            TokenKind::Operator(op)
                if !matches!(
                    op,
                    Operator::ParenLeft
                        | Operator::ParenRight
                        | Operator::BarackLeft
                        | Operator::BarackRight
                        | Operator::BraceLeft
                        | Operator::BraceRight
                        | Operator::Comma
                        | Operator::Colon
                        | Operator::Dot
                        | Operator::SemiColon
                ) && self
                    .facts
                    .is_none_or(|facts| facts.operators.contains(&token.start)) =>
            {
                push(&mut self.output, start, end, 13, 0)
            }
            _ => {}
        }
    }

    fn string(&mut self, start: usize, end: usize, role: Option<&StringRole>) {
        match role {
            Some(StringRole::Import(Some(name))) => {
                push(&mut self.output, start + name.start, start + name.end, 0, 0);
            }
            Some(StringRole::Import(None)) => {}
            Some(StringRole::Format(ranges)) => {
                let mut cursor = start;
                for range in ranges {
                    push(&mut self.output, cursor, start + range.start, 11, 0);
                    push(
                        &mut self.output,
                        start + range.start,
                        start + range.end,
                        11,
                        1 << 7,
                    );
                    cursor = start + range.end;
                }
                push(&mut self.output, cursor, end, 11, 0);
            }
            None => split_lines(&mut self.output, self.source, start, end, 11),
        }
    }

    fn comment(&mut self, start: usize, end: usize) {
        let text = self.source[start..end].trim_end_matches('\r');
        if let Some((directive, args)) = docs::directive(text) {
            push(&mut self.output, start, start + 2, 10, 0);
            let directive_end = start + 5 + directive.len();
            push(&mut self.output, start + 2, directive_end, 0, 0);
            if !args.is_empty() {
                push(
                    &mut self.output,
                    directive_end + 1,
                    start + text.len(),
                    10,
                    0,
                );
            }
            return;
        }
        let mut cursor = start;
        while let Some((link, rest)) = self.doc_links.split_first()
            && link.start < end
        {
            split_lines(&mut self.output, self.source, cursor, link.start, 10);
            push_classification(&mut self.output, link.start, link.end, &link.classification);
            cursor = link.end;
            self.doc_links = rest;
        }
        split_lines(&mut self.output, self.source, cursor, end, 10);
    }

    pub(crate) fn finish(self) -> Vec<SemanticToken> {
        debug_assert!(self.doc_links.is_empty());
        self.output
    }
}

fn push_classification(
    output: &mut Vec<SemanticToken>,
    start: usize,
    end: usize,
    mark: &Classification,
) {
    let modifiers = if mark.builtin {
        mark.modifiers | DEFAULT_LIBRARY
    } else {
        mark.modifiers
    };
    push(output, start, end, mark.kind as u32, modifiers);
}

fn push(output: &mut Vec<SemanticToken>, start: usize, end: usize, kind: u32, modifiers: u32) {
    if start < end {
        output.push(SemanticToken {
            range: (start as u32..end as u32).into(),
            kind: TokenTypeId(kind),
            modifiers,
        });
    }
}

fn split_lines(output: &mut Vec<SemanticToken>, source: &str, start: usize, end: usize, kind: u32) {
    let mut cursor = start;
    for line in source[start..end].split('\n') {
        push(
            output,
            cursor,
            cursor + line.trim_end_matches('\r').len(),
            kind,
            0,
        );
        cursor += line.len() + 1;
    }
}
