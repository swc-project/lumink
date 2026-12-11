//! Project declaration facts and source fragments into the server token legend.

use super::{Classification, Facts, TokenFacts};
use crate::collect::{SourceOffsets, SourceToken};
use gosyn::token::{LitKind, Operator, Token};
use lumink_core::{SemanticToken, TokenTypeId};

const DEFAULT_LIBRARY: u32 = 1 << 2;

pub(crate) struct Projection<'a> {
    source: &'a str,
    offsets: &'a SourceOffsets,
    facts: &'a Facts,
    output: Vec<SemanticToken>,
}

impl<'a> Projection<'a> {
    pub(crate) fn new(source: &'a str, offsets: &'a SourceOffsets, facts: &'a Facts) -> Self {
        Self {
            source,
            offsets,
            facts,
            output: Vec::new(),
        }
    }

    #[inline(always)]
    pub(crate) fn token(&mut self, original: SourceToken<'_>, facts: TokenFacts<'_>) {
        let token = original.lexical;
        let start = original.start as usize;
        let end = original.end as usize;
        match &token.token {
            Token::Literal(LitKind::Ident, _) => {
                if let Some(mark) = facts.name {
                    push_classification(&mut self.output, start, end, mark);
                }
            }
            Token::Keyword(_) => push(&mut self.output, start, end, 9, 0),
            Token::Literal(LitKind::String, _) if facts.import_string => {
                if let Some(&(start, end)) = self.facts.import_names.get(&token.start) {
                    push(
                        &mut self.output,
                        self.offsets.byte(start) as usize,
                        self.offsets.byte(end) as usize,
                        0,
                        0,
                    );
                }
            }
            Token::Literal(LitKind::String, _) if self.facts.formats.contains_key(&token.start) => {
                let mut cursor = start;
                for range in &self.facts.formats[&token.start] {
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
            Token::Literal(LitKind::String, _) => {
                split_lines(&mut self.output, self.source, start, end, 11)
            }
            Token::Literal(_, _) => push(&mut self.output, start, end, 12, 0),
            Token::Comment(_) => comment(&mut self.output, self.source, start, end, self.facts),
            Token::Operator(op)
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
                ) && self.facts.operators.contains(&token.start)
                    && !self.facts.suppressed_operators.contains(&token.start) =>
            {
                push(&mut self.output, start, end, 13, 0)
            }
            _ => {}
        }
    }

    pub(crate) fn finish(self) -> Vec<SemanticToken> {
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
            range: start as u32..end as u32,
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

fn comment(output: &mut Vec<SemanticToken>, source: &str, start: usize, end: usize, facts: &Facts) {
    let text = source[start..end].trim_end_matches('\r');
    if let Some(tail) = text.strip_prefix("//go:") {
        let (directive, args) = tail.split_once(' ').unwrap_or((tail, ""));
        if matches!(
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
        ) {
            push(output, start, start + 2, 10, 0);
            let directive_end = start + 5 + directive.len();
            push(output, start + 2, directive_end, 0, 0);
            if !args.is_empty() {
                push(output, directive_end + 1, start + text.len(), 10, 0);
            }
            return;
        }
    }
    let mut line_start = start;
    for line in text.split('\n') {
        let mut cursor = 0;
        let mut search = 0;
        while let Some(open) = line[search..].find('[') {
            let open = search + open + 1;
            let Some(close) = line[open..].find(']').map(|i| i + open) else {
                break;
            };
            let name_start = open + usize::from(line[open..close].starts_with('*'));
            let name = &line[name_start..close];
            let url = line[close + 1..].strip_prefix(':').is_some_and(|tail| {
                let target = tail.trim_start();
                // Check a bounded scheme prefix. Searching the entire tail
                // for each bracketed name makes long comment lines quadratic.
                [
                    "file://",
                    "ftp://",
                    "gopher://",
                    "http://",
                    "https://",
                    "mailto://",
                    "nntp://",
                ]
                .into_iter()
                .any(|scheme| target.starts_with(scheme))
            });
            if !url && let Some(classifications) = facts.doc_links.get(name) {
                push(output, line_start + cursor, line_start + name_start, 10, 0);
                let mut pos = name_start;
                for (segment, mark) in name.split('.').zip(classifications) {
                    if pos > name_start {
                        push(output, line_start + pos, line_start + pos + 1, 10, 0);
                        pos += 1;
                    }
                    push_classification(
                        output,
                        line_start + pos,
                        line_start + pos + segment.len(),
                        mark,
                    );
                    pos += segment.len();
                }
                cursor = close;
            }
            search = close + 1;
        }
        push(
            output,
            line_start + cursor,
            line_start + line.trim_end_matches('\r').len(),
            10,
            0,
        );
        line_start += line.len() + 1;
    }
}
