use crate::lexer::{self, Lexeme};
use crate::reduction::{Field, Names, Reduction, Section};
use crate::token::{TokenKind, TokenKind::*};
use crate::{
    Event, EventKind, NameRole, Output, ParseError, Sink, TokenId, TypeCandidate, span_text,
};

mod declarations;
mod expressions;
mod recovery;
mod statements;

#[derive(Clone, Copy)]
enum Target {
    Both,
    Structural,
    Direct,
    // The interpretation of *T and new(T) depends on the binding of T.
    IfType {
        root: TokenId,
        builtin: Option<TokenId>,
    },
}

pub(crate) fn run<const REDUCTIONS: bool, S: Sink + ?Sized>(
    source: &str,
    sink: &mut S,
) -> Result<Output, ParseError> {
    u32::try_from(source.len()).map_err(|_| ParseError::SourceTooLarge)?;
    let (tokens, input) = lexer::scan(source);
    let mut output = Output {
        tokens,
        ..Output::default()
    };
    let mut parser = Parser::<REDUCTIONS> {
        delivered: 0,
        errors: Vec::new(),
        candidates: Vec::new(),
        source,
        input: &input,
        output: &mut output,
        cursor: 0,
        depth: 0,
    };
    parser.file(sink);
    parser.flush(sink);
    Ok(output)
}

struct Parser<'a, const REDUCTIONS: bool> {
    delivered: usize,
    // Physical token indices. Only the current declaration can roll back.
    errors: Vec<usize>,
    // Names that could still become type arguments in the current declaration.
    candidates: Vec<(TokenId, NameRole)>,
    source: &'a str,
    input: &'a [Lexeme],
    output: &'a mut Output,
    cursor: usize,
    depth: u32,
}

type Parsed<T = ()> = Result<T, ()>;

impl<const REDUCTIONS: bool> Parser<'_, REDUCTIONS> {
    fn emit(&mut self, event: Reduction) {
        if REDUCTIONS {
            self.output.reductions.push(event);
        }
    }

    fn finish_section(&mut self, section: Section) {
        if REDUCTIONS {
            self.output
                .sections
                .push((section, self.output.reductions.len()));
        }
    }

    fn role(&mut self, id: TokenId, role: NameRole) {
        self.mark(id, role, Target::Both);
    }

    fn mark(&mut self, id: TokenId, role: NameRole, target: Target) {
        let token = &mut self.output.tokens[id as usize];
        match target {
            Target::Both => {
                token.role = Some(role);
                token.structural_role = Some(role);
            }
            Target::Direct => token.role = Some(role),
            Target::Structural => token.structural_role = Some(role),
            Target::IfType { root, builtin } if REDUCTIONS => {
                self.output.type_candidates.push(TypeCandidate {
                    id,
                    role,
                    root,
                    builtin,
                });
            }
            _ => {}
        }
    }

    fn text(&self, id: TokenId) -> &str {
        let token = &self.output.tokens[id as usize];
        span_text(self.source, token.span)
    }

    // Comments are absent from grammar input, so Comment is a safe EOF
    // sentinel. bump never advances beyond the input, even during recovery.
    fn kind(&self, offset: usize) -> TokenKind {
        self.input
            .get(self.cursor + offset)
            .map_or(Comment, |item| item.kind)
    }

    fn at(&self, kind: TokenKind) -> bool {
        self.kind(0) == kind
    }

    fn bump(&mut self) -> Parsed<TokenId> {
        let item = self.input.get(self.cursor).ok_or(())?;
        self.cursor += 1;
        Ok(item.id)
    }

    fn eat(&mut self, kind: TokenKind) -> bool {
        if !self.at(kind) {
            return false;
        }
        self.cursor += 1;
        true
    }

    fn expect(&mut self, kind: TokenKind) -> Parsed<TokenId> {
        if !self.at(kind) {
            return Err(());
        }
        self.bump()
    }

    fn separator(&mut self) -> Parsed {
        if self.eat(Semicolon) || self.at(BraceRight) || self.at(ParenRight) || self.at(Comment) {
            Ok(())
        } else {
            Err(())
        }
    }

    fn descend(&mut self) -> Parsed {
        // Bound the native stack on incomplete editor input. Binary chains
        // and suffixes are iterative and don't consume this budget.
        if self.depth >= 80 {
            return Err(());
        }
        self.depth += 1;
        Ok(())
    }

    fn name_list(&mut self, role: NameRole) -> Parsed<Names> {
        let first = self.expect(Ident)?;
        let mut last = first;
        loop {
            self.role(last, role);
            if !self.eat(Comma) {
                break;
            }
            last = self.expect(Ident)?;
        }
        Ok(Names { first, last })
    }

    fn after_names(&self) -> usize {
        let mut offset = 1;
        while self.kind(offset) == Comma && self.kind(offset + 1) == Ident {
            offset += 2;
        }
        offset
    }

    // A suffix can change the role of an earlier name. Commit roles only
    // when leaving a declaration, including comments before the next one.
    fn flush(&mut self, sink: &mut (impl Sink + ?Sized)) {
        for i in 0..self.errors.len() {
            let index = self.errors[i];
            let offset = self
                .output
                .tokens
                .get(index)
                .map_or(self.source.len() as u32, |token| token.span.start);
            self.output.error.get_or_insert(offset);
            self.deliver(index, sink);
            sink.event(Event {
                kind: EventKind::Error,
                span: (offset..offset).into(),
            });
        }
        self.errors.clear();
        self.deliver(self.physical(self.cursor), sink);
        self.candidates.clear();
    }

    fn deliver(&mut self, end: usize, sink: &mut (impl Sink + ?Sized)) {
        for token in &self.output.tokens[self.delivered..end] {
            sink.event(token.event());
        }
        self.delivered = end;
    }
}
