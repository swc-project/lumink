use super::{Block, Hole, Host, Kind, Part, Sink, declarations, go};
use crate::{ascii, code, markup::Place};

/// Depth is independent of the HTML element tree. Each entry represents a
/// control block or a component call with children, never an expression.
#[derive(Default)]
pub(super) struct State {
    blocks: Vec<Block>,
    overflow: usize,
    ended: bool,
}

pub(super) const MAX_DEPTH: usize = 48;

impl State {
    pub(super) fn inject<'s>(
        &mut self,
        source: &'s str,
        at: usize,
        place: Place<'s>,
        sink: &mut Host<'s, '_, impl Sink<Part<'s>>>,
    ) -> Option<usize> {
        let tail = &source[at..];
        let ch = tail.as_bytes()[0];
        match place {
            Place::Tag { name, .. } => {
                sink.token(Part::TagName(name), at..at + name.len());
                return Some(at + name.len());
            }
            Place::Value { quote: Some(_), .. } => return None,
            Place::Value { .. } if ch != b'{' => return None,
            Place::Attribute { .. } if ch == b'}' => {
                sink.token(Part::ChildBrace(false), at..at + 1);
                sink.close_condition(at + 1);
                return Some(at + 1);
            }
            _ => {}
        }
        if ch == b'{' {
            return Some(expression(source, at, sink));
        }
        let bytes = source.as_bytes();
        let boundary = at == 0
            || bytes[at - 1].is_ascii_whitespace()
            || matches!(bytes[at - 1], b'>' | b'}' | b'{');
        if ch == b'/'
            && boundary
            && let Some(end) = go::literal(source, at)
        {
            go::scan(source, at..end, false, sink);
            return Some(end);
        }
        if place == Place::Text {
            if ch == b'}' {
                return Some(self.end(source, at, sink));
            }
            if ch == b'@' && boundary && go::is_name(source, at + 1) {
                return Some(self.call(source, at, sink));
            }
        }

        if !boundary || !matches!(ch, b'i' | b'f' | b's' | b'c' | b'd' | b'e') {
            return None;
        }
        self.control(source, at, matches!(place, Place::Attribute { .. }), sink)
    }

    fn control<'s>(
        &mut self,
        source: &'s str,
        at: usize,
        attr: bool,
        sink: &mut Host<'s, '_, impl Sink<Part<'s>>>,
    ) -> Option<usize> {
        let bytes = source.as_bytes();
        let tail = &source[at..];
        let start = before_indent(bytes, at);
        if !attr && start > 0 && !matches!(bytes[start - 1], b'>' | b'{' | b'}' | b'\r' | b'\n') {
            return None;
        }
        let word = &tail[..ascii::word_len(tail.as_bytes())];
        let next = at + word.len();
        let after = next + ascii::skip_spaces(&bytes[next..]);
        let block = match word {
            "case" | "default" if !attr && self.blocks.last() == Some(&Block::Switch) => {
                let colon = head_end(source, after, b':')?;
                sink.open(Part::Case(word == "default"), start);
                go::scan(source, at..colon + 1, false, sink);
                sink.close(colon + 1);
                return Some(colon + 1);
            }
            "if" => Block::If,
            "for" if !attr => Block::For,
            "switch" if !attr => Block::Switch,
            "else" if matches!(bytes.get(after..after + 3), Some(b"if " | b"if\t")) => {
                Block::ElseIf
            }
            "else" if bytes.get(after) == Some(&b'{') => Block::Else,
            _ => return None,
        };
        if next == after && !matches!(bytes.get(next), Some(b'(' | b'{')) {
            return None;
        }
        let brace = head_end(source, after, b'{')?;
        let stop = if block == Block::ElseIf {
            after + 3
        } else {
            after
        };
        if attr {
            sink.open_condition(block, start, at..stop, brace);
        } else if self.blocks.len() == MAX_DEPTH {
            self.overflow += 1;
            go::scan(source, at..brace + 1, false, sink);
        } else {
            sink.open(Part::Block(block), start);
            if matches!(block, Block::If | Block::ElseIf) {
                go::scan(source, at..stop, false, sink);
                sink.open(Part::Head(block), stop);
                go::scan(source, stop..brace + 1, false, sink);
                sink.close(brace + 1);
            } else if matches!(block, Block::For | Block::Switch) {
                sink.open(Part::Head(block), start);
                go::scan(source, at..brace + 1, false, sink);
                sink.close(brace + 1);
            } else {
                go::scan(source, at..brace + 1, false, sink);
            }
            sink.open(Part::Content(block), brace + 1);
            self.blocks.push(block);
        }
        Some(brace + 1)
    }

    fn call<'s>(&mut self, source: &'s str, start: usize, sink: &mut impl Sink<Part<'s>>) -> usize {
        sink.open(Part::Import, start);
        sink.token(Part::At, start..start + 1);
        let bytes = source.as_bytes();
        let mut at = start + 1;
        while go::is_name(source, at) {
            let end = code::ident_end(source, at, b"");
            if bytes.get(end) == Some(&b'.') {
                sink.token(
                    Part::Go(go::Token::Word(&source[at..end], go::Role::Qualifier)),
                    at..end,
                );
                sink.token(Part::Capture(Kind::Type), at..end);
            } else {
                sink.token(Part::Component, at..end);
            }
            at = end;
            if bytes.get(at) == Some(&b'[') {
                let close = go::close(source, at);
                let end = close + usize::from(close < source.len());
                go::scan(source, at..end, false, sink);
                at = end;
            }
            if matches!(bytes.get(at), Some(b'(' | b'{')) {
                let close = go::close(source, at);
                let end = close + usize::from(close < source.len());
                bracket(source, at, sink);
                sink.open(Part::Arguments, at + 1);
                go::scan(source, at + 1..end, false, sink);
                sink.close(end);
                at = end;
            }
            if bytes.get(at) != Some(&b'.') {
                break;
            }
            sink.token(Part::Go(go::Token::Punctuation(".")), at..at + 1);
            at += 1;
        }
        let child = at + ascii::skip_spaces(&bytes[at..]);
        if bytes.get(child) == Some(&b'{') && !source[child..].starts_with("{{") {
            if self.blocks.len() == MAX_DEPTH {
                self.overflow += 1;
                sink.close(at);
            } else {
                self.blocks.push(Block::Children);
                sink.open(Part::Content(Block::Children), at);
            }
            sink.token(Part::ChildBrace(true), child..child + 1);
            return child + 1;
        }
        sink.close(at);
        at
    }

    fn end<'s>(&mut self, source: &'s str, at: usize, sink: &mut impl Sink<Part<'s>>) -> usize {
        let end = at + 1;
        if self.overflow != 0 {
            self.overflow -= 1;
            bracket(source, at, sink);
            return end;
        }
        let block = self.blocks.pop();
        if block == Some(Block::Children) {
            sink.token(Part::ChildBrace(false), at..end);
        } else if let Some(block @ (Block::For | Block::Switch)) = block {
            sink.token(Part::Head(block), before_indent(source.as_bytes(), at)..end);
            bracket(source, at, sink);
        } else {
            bracket(source, at, sink);
        }
        sink.close(end);
        sink.close(end);
        if block.is_some() {
            return end;
        }
        if let Some(next) = declarations::until_body(source, end, sink) {
            next
        } else {
            self.ended = true;
            source.len()
        }
    }

    pub(super) fn finish<'s>(self, end: usize, sink: &mut impl Sink<Part<'s>>) {
        if !self.ended {
            for _ in 0..=self.blocks.len() {
                sink.close(end);
                sink.close(end);
            }
        }
    }
}

fn bracket<'s>(source: &'s str, at: usize, sink: &mut impl Sink<Part<'s>>) {
    sink.token(
        Part::Go(go::Token::Punctuation(&source[at..at + 1])),
        at..at + 1,
    );
}

pub(super) fn before_indent(bytes: &[u8], mut at: usize) -> usize {
    while at > 0 && matches!(bytes[at - 1], b' ' | b'\t') {
        at -= 1;
    }
    at
}

// Bound speculative lookahead for text beginning with words such as "if".
// Ignore delimiters in strings, function arguments and index expressions.
fn head_end(source: &str, start: usize, delim: u8) -> Option<usize> {
    let source = &source[..source.floor_char_boundary(start.saturating_add(4096))];
    let bytes = source.as_bytes();
    let mut at = start;
    let mut depth = 0usize;
    while let Some(&b) = bytes.get(at) {
        if matches!(b, b'\n' | b'\r' | b'}') {
            return None;
        }
        if b == delim && depth == 0 {
            return Some(at);
        }
        if b == b'<'
            && (at == start || bytes[at - 1].is_ascii_whitespace())
            && bytes
                .get(at + 1)
                .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'/')
        {
            return None;
        }
        if let Some(end) = go::literal(source, at) {
            at = end;
            continue;
        }
        match b {
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth = depth.saturating_sub(1),
            _ => {}
        }
        at += 1;
    }
    None
}

fn expression<'s>(source: &'s str, start: usize, sink: &mut impl Sink<Part<'s>>) -> usize {
    let bytes = source.as_bytes();
    let (hole, width) = match bytes.get(start + 1) {
        Some(b'{') => (Hole::Raw, 2),
        Some(b'!') => (Hole::Render, 2),
        _ => (Hole::Value, 1),
    };
    let close = go::close(source, start);
    let end = close + usize::from(close < source.len());
    let stop = if hole == Hole::Raw && close < source.len() && bytes[close - 1] == b'}' {
        close - 1
    } else {
        close
    };
    let mut begin = start + width;
    if hole != Hole::Raw {
        begin += ascii::skip_spaces(&bytes[begin..]);
    }
    sink.open(Part::Hole(hole), start);
    if hole != Hole::Raw {
        let kind = if hole == Hole::Value {
            Kind::Embedded
        } else {
            Kind::Function
        };
        sink.token(Part::Capture(kind), start..end);
    }
    sink.token(Part::Start(hole), start..begin);
    match hole {
        Hole::Value => sink.token(Part::Capture(Kind::Bracket), start..start + 1),
        Hole::Render => sink.token(Part::RenderMark, start..start + width),
        Hole::Raw => {}
    }
    go::scan(source, begin..stop, false, sink);
    if stop < end {
        if hole == Hole::Value {
            sink.token(Part::Capture(Kind::Bracket), stop..end);
        }
        sink.token(Part::End(hole), stop..end);
    }
    sink.close(end);
    end
}
