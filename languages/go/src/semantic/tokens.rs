//! Project declaration facts and source fragments into the server token legend.

use lumink_core::{SemanticToken, TokenTypeId};
use lumink_parser_go::Token;
use lumink_parser_go::token::{LitKind, Operator, TokenGroup};

use super::{Classification, FORMAT, Facts, Kind, StringRole, docs};

const DEFAULT_LIBRARY: u32 = 1 << 2;

struct Projection<'a> {
    source: &'a str,
    doc_links: &'a [docs::Mark],
    output: Vec<SemanticToken>,
}

pub(crate) fn project(source: &str, tokens: &[Token], facts: &Facts) -> Vec<SemanticToken> {
    let mut projection = Projection {
        source,
        doc_links: &facts.doc_links,
        output: Vec::new(),
    };
    for (id, token) in tokens.iter().enumerate() {
        let (start, end) = (token.span.start as usize, token.span.end as usize);
        match token.kind.group() {
            TokenGroup::Literal(LitKind::Ident) => {
                if let Some(mark) = facts.marks[id].as_ref() {
                    push_classification(&mut projection.output, start, end, mark);
                } else if token.recovered {
                    push(&mut projection.output, start, end, Kind::Variable as u32, 0);
                }
            }
            TokenGroup::Keyword(_) => push(&mut projection.output, start, end, 9, 0),
            TokenGroup::Literal(LitKind::String) => {
                projection.string(start, end, facts.strings.get(&id))
            }
            TokenGroup::Literal(_) => push(&mut projection.output, start, end, 12, 0),
            TokenGroup::Comment => projection.comment(start, end),
            TokenGroup::Operator(op)
                if !matches!(
                    op,
                    Operator::ParenLeft
                        | Operator::ParenRight
                        | Operator::BracketLeft
                        | Operator::BracketRight
                        | Operator::BraceLeft
                        | Operator::BraceRight
                        | Operator::Comma
                        | Operator::Colon
                        | Operator::Dot
                        | Operator::Semicolon
                ) && (token.recovered || facts.operators[id]) =>
            {
                push(&mut projection.output, start, end, 13, 0)
            }
            _ => {}
        }
    }

    debug_assert!(projection.doc_links.is_empty());
    projection.output
}

impl Projection<'_> {
    #[inline(never)]
    fn string(&mut self, start: usize, end: usize, role: Option<&StringRole>) {
        let kind = Kind::String as u32;
        match role {
            Some(StringRole::Import(Some(name))) => {
                push(&mut self.output, start + name.start, start + name.end, 0, 0);
            }
            Some(StringRole::Import(None)) => {}
            Some(StringRole::Format(ranges)) => {
                let mut cursor = start;
                for range in ranges {
                    push(&mut self.output, cursor, start + range.start, kind, 0);
                    push(
                        &mut self.output,
                        start + range.start,
                        start + range.end,
                        kind,
                        FORMAT,
                    );
                    cursor = start + range.end;
                }
                push(&mut self.output, cursor, end, kind, 0);
            }
            None => split_lines(&mut self.output, self.source, start, end, kind),
        }
    }

    #[inline(never)]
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
