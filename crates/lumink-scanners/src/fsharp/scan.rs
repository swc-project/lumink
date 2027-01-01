//! First-byte dispatch with bounded recursion only for interpolation holes.
//! All other nesting is tracked by local counters.

mod declarations;
mod literals;
mod words;

use super::{FSharp, Part, Quote, Role};
use crate::{
    ascii::{line_end, next_char, skip_spaces},
    code::ident_end,
    projection::Sink,
};

pub(super) fn scan(_: FSharp, source: &str, out: &mut impl Sink<Part>) {
    Scanner {
        src: source,
        bytes: source.as_bytes(),
        out,
        depth: 0,
    }
    .code(0);
}

struct Scanner<'a, S> {
    src: &'a str,
    bytes: &'a [u8],
    out: &'a mut S,
    depth: usize,
}

#[derive(Clone, Copy, Default, Eq, PartialEq)]
enum Position {
    #[default]
    Expression,
    Pattern,
    Case,
    Field,
    Type,
}

#[derive(Default)]
struct State {
    position: Position,
    after_value: bool,
    declaring_type: bool,
    case_fields: bool,
    labelled_field: bool,
    braces: usize,
    angles: usize,
}

impl<S: Sink<Part>> Scanner<'_, S> {
    #[inline]
    fn token(&mut self, role: Role, start: usize, end: usize) {
        self.out.token(
            Part {
                role,
                in_hole: self.depth != 0,
            },
            start..end,
        );
    }

    fn open(&mut self, role: Role, start: usize) {
        self.out.open(
            Part {
                role,
                in_hole: self.depth != 0,
            },
            start,
        );
    }

    fn space(&self, at: usize) -> usize {
        at + skip_spaces(&self.bytes[at..])
    }

    fn ident(&self, at: usize) -> usize {
        match self.bytes.get(at) {
            Some(b'a'..=b'z' | b'A'..=b'Z' | b'_') => ident_end(self.src, at, b"'"),
            Some(b'`') if self.bytes.get(at + 1) == Some(&b'`') => {
                let mut i = at + 2;
                while i < self.bytes.len() && !matches!(self.bytes[i], b'\r' | b'\n') {
                    if self.bytes[i..].starts_with(b"``") {
                        return i + 2;
                    }
                    i += 1;
                }
                i
            }
            Some(c)
                if !c.is_ascii()
                    && unicode_ident::is_xid_start(self.src[at..].chars().next().unwrap()) =>
            {
                ident_end(self.src, at, b"'")
            }
            _ => at,
        }
    }

    fn path_end(&self, mut at: usize) -> usize {
        while self.bytes.get(at) == Some(&b'.') {
            let end = self.ident(at + 1);
            if end == at + 1 {
                break;
            }
            at = end;
        }
        at
    }

    fn code(&mut self, mut at: usize) -> usize {
        let mut state = State::default();
        while let Some(&c) = self.bytes.get(at) {
            let rest = &self.bytes[at..];
            if state.case_fields && c == b'|' && !rest.starts_with(b"|>") {
                self.token(Role::CaseBar, at, at + 1);
                self.out.close(at + 1);
                state.case_fields = false;
                state.after_value = false;
                state.position = Position::Case;
                at += 1;
                continue;
            }
            if state.case_fields && matches!(c, b'\r' | b'\n' | b'}') {
                self.out.close(at);
                state.case_fields = false;
            }
            match c {
                b' ' | b'\t' => at = self.space(at),
                b'\r' | b'\n' => {
                    state.after_value = false;
                    state.position = if state.braces != 0 {
                        Position::Field
                    } else {
                        Position::Expression
                    };
                    at += 1;
                }
                b'/' if rest.starts_with(b"//") => {
                    let end = at + line_end(rest);
                    // Zed accepts extra slashes. Ionide reserves Markdown for exactly three.
                    let doc =
                        rest.starts_with(b"///") && (!S::SCOPES || rest.get(3) != Some(&b'/'));
                    self.token(Role::LineComment(doc), at, end);
                    if S::SCOPES && doc && self.space(at + 3) < end {
                        self.token(Role::DocParagraph, at + 3, end);
                    }
                    at = end;
                }
                b'(' if rest.starts_with(b"(*") && !rest.starts_with(b"(*)") => {
                    at = self.block_comment(at)
                }
                b'#' => at = self.directive(at),
                b'"' | b'@' | b'$' if let Some(quote) = self.quote(at) => {
                    at = self.string(at, quote);
                    state.after_value = true;
                }
                b'\'' => {
                    at = self.apostrophe(at);
                    state.after_value = true;
                }
                b'0'..=b'9' => {
                    at = self.number(at);
                    state.after_value = true;
                }
                b'(' if rest.starts_with(b"(*)") => {
                    self.token(Role::Bracket, at, at + 1);
                    self.token(Role::Operator, at + 1, at + 2);
                    self.token(Role::Compound, at + 1, at + 2);
                    self.token(Role::Bracket, at + 2, at + 3);
                    state.after_value = true;
                    at += 3;
                }
                b'(' if rest.starts_with(b"()") => {
                    self.token(Role::Unit, at, at + 2);
                    at += 2;
                    state.after_value = true;
                }
                b'}' if self.depth != 0 && state.braces == 0 => break,
                b':' if self.depth != 0 && state.braces == 0 => {
                    self.token(Role::Delimiter, at, at + 1);
                    at += 1;
                    let end = memchr::memchr2(b'}', b'"', &self.bytes[at..])
                        .map_or(self.bytes.len(), |i| at + i);
                    self.token(Role::Format, at, end);
                    at = end;
                }
                b'[' if rest.starts_with(b"[<") => at = self.attribute(at),
                b'[' | b'{' | b'|'
                    if matches!(rest, [b'[' | b'{', b'|', ..] | [b'|', b']' | b'}', ..]) =>
                {
                    self.token(Role::Fence, at, at + 2);
                    self.token(Role::Symbol, at, at + 1);
                    self.token(Role::Symbol, at + 1, at + 2);
                    if c == b'{' {
                        state.braces += 1;
                        state.position = Position::Field;
                    }
                    if rest[1] == b'}' {
                        state.braces = state.braces.saturating_sub(1);
                    }
                    state.after_value = c == b'|';
                    at += 2;
                }
                b'(' | b')' | b'{' | b'}' | b'[' | b']' => {
                    self.token(Role::Bracket, at, at + 1);
                    match c {
                        b'{' => {
                            state.braces += 1;
                            state.position = Position::Field;
                        }
                        b'}' => {
                            state.braces = state.braces.saturating_sub(1);
                            state.position = Position::Expression;
                        }
                        b')' | b']' if state.position == Position::Type => {
                            state.position = Position::Expression
                        }
                        _ => {}
                    }
                    state.after_value = matches!(c, b')' | b'}' | b']');
                    at += 1;
                }
                b',' | b';' => {
                    let end = at + 1 + usize::from(rest.starts_with(b";;"));
                    self.token(Role::Delimiter, at, end);
                    if c == b';' {
                        state.position = if state.braces > 0 {
                            Position::Field
                        } else {
                            Position::Expression
                        };
                    }
                    state.after_value = false;
                    at = end;
                }
                b'<' | b'@'
                    if rest.starts_with(b"<@")
                        || rest.starts_with(b"@>")
                        || rest.starts_with(b"@@>") =>
                {
                    let end =
                        at + 2 + usize::from(rest.starts_with(b"<@@") || rest.starts_with(b"@@>"));
                    self.token(Role::Special, at, end);
                    for pos in at..end {
                        self.token(Role::Symbol, pos, pos + 1);
                    }
                    at = end;
                }
                b'<' if state.after_value
                    && at > 0
                    && !self.bytes[at - 1].is_ascii_whitespace()
                    && matches!(rest.get(1), Some(b'a'..=b'z' | b'A'..=b'Z' | b'\'' | b'_')) =>
                {
                    self.token(Role::Operator, at, at + 1);
                    state.angles += 1;
                    state.position = Position::Type;
                    at += 1;
                }
                b'>' if state.angles > 0 => {
                    self.token(Role::Operator, at, at + 1);
                    state.angles -= 1;
                    if state.angles == 0 {
                        state.position = Position::Expression;
                    }
                    at += 1;
                }
                _ if symbol(c) => at = self.operator(at, &mut state),
                _ => {
                    let end = self.ident(at);
                    if end == at {
                        at = next_char(self.src, at);
                    } else {
                        at = self.word(at, end, &mut state);
                    }
                }
            }
        }
        if state.case_fields {
            self.out.close(at);
        }
        at
    }

    fn quote(&self, at: usize) -> Option<usize> {
        match &self.bytes[at..] {
            [b'"', ..] => Some(at),
            [b'@' | b'$', b'"', ..] => Some(at + 1),
            [b'@', b'$', b'"', ..]
            | [b'$', b'@', b'"', ..]
            | [b'$', b'$', b'"', b'"', b'"', ..] => Some(at + 2),
            _ => None,
        }
    }

    fn operator(&mut self, start: usize, state: &mut State) -> usize {
        let mut end = start + 1;
        while let Some(&c) = self.bytes.get(end) {
            if !symbol(c)
                || self.bytes[end..].starts_with(b"//")
                || matches!(c, b'$' | b'@') && self.quote(end).is_some()
            {
                break;
            }
            end += 1;
        }
        let op = &self.src[start..end];
        if op == "*" {
            state.labelled_field = false;
        }
        state.after_value = false;
        let role = match op {
            "|" => {
                state.position = if state.declaring_type {
                    Position::Case
                } else {
                    Position::Pattern
                };
                Role::CaseBar
            }
            "->" if state.position != Position::Type => {
                state.position = Position::Expression;
                Role::Arrow
            }
            "<-" | "->" => Role::Assign,
            // TextMate treats the parts of these operators as separate
            // symbol runs. The syntax query preserves the compound token.
            ">=" | "<=" | "::" | "++" | "--" => {
                self.token(Role::Compound, start, end);
                self.token(Role::Symbol, start, start + 1);
                self.token(Role::Symbol, start + 1, end);
                return end;
            }
            "." => {
                state.position = Position::Field;
                Role::Dot
            }
            ":" | ":>" | ":?>" | ":?" => {
                state.position = Position::Type;
                if op == ":" {
                    Role::Delimiter
                } else {
                    Role::Operator
                }
            }
            _ => {
                if op == "=" || state.position == Position::Field {
                    state.position = Position::Expression;
                }
                Role::Operator
            }
        };
        self.token(role, start, end);
        end
    }
}

fn symbol(c: u8) -> bool {
    matches!(
        c,
        b'!' | b'%'
            | b'&'
            | b'*'
            | b'+'
            | b'-'
            | b'.'
            | b'/'
            | b':'
            | b'<'
            | b'='
            | b'>'
            | b'?'
            | b'@'
            | b'^'
            | b'|'
            | b'~'
            | b'$'
    )
}
