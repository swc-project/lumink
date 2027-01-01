//! Dispatch by leading byte. A command position can introduce a keyword,
//! cmdlet or pipeline. Ordinary command arguments do not acquire those roles.

mod literals;

use crate::ascii;

use super::{Group, Operator, Part, PowerShell, Sink, Variable, words};

const MAX_DEPTH: u8 = 48;

pub(super) fn scan(_: PowerShell, source: &str, sink: &mut impl Sink<Part>) {
    let pos = usize::from(source.starts_with('\u{feff}')) * '\u{feff}'.len_utf8();
    Scanner { source, pos, sink }.code(None, 0);
}

struct Scanner<'src, 'out, S> {
    source: &'src str,
    pos: usize,
    sink: &'out mut S,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Position {
    Command,
    Argument,
    Expression,
    Parameters,
}

impl<'src, S: Sink<Part>> Scanner<'src, '_, S> {
    fn bytes(&self) -> &'src [u8] {
        self.source.as_bytes()
    }

    fn byte(&self, index: usize) -> u8 {
        self.bytes().get(index).copied().unwrap_or_default()
    }

    fn spaces(&self, at: usize) -> usize {
        at + ascii::skip_spaces(&self.bytes()[at..])
    }

    fn emit(&mut self, part: Part, end: usize) {
        self.sink.token(part, self.pos..end);
        self.pos = end;
    }

    fn single(&mut self, part: Part) {
        self.emit(part, self.pos + 1);
    }

    fn code(&mut self, group: Option<Group>, depth: u8) {
        use Position::{Argument, Command, Expression};
        let mut position = Command;
        let mut pending_assignment = false;
        let mut assignments = 0;
        let mut last = self.pos;
        let mut continued = false;
        while self.pos < self.source.len() {
            let start = self.pos;
            let b = self.bytes()[start];
            let next = self.byte(start + 1);
            match b {
                b' ' | b'\t' => {
                    self.pos = self.spaces(start);
                    continue;
                }
                b')' | b'}' | b']' if group.is_some() => break,
                b'\r' | b'\n' if continued || pending_assignment => {
                    self.pos += 1;
                    continue;
                }
                b'\r' | b'\n' | b';' => {
                    for _ in 0..assignments {
                        self.sink.close(last);
                    }
                    assignments = 0;
                    if b == b';' {
                        self.single(Part::Semicolon);
                    } else {
                        self.pos += 1;
                    }
                    pending_assignment = false;
                    continued = false;
                    position = Command;
                    continue;
                }
                b'#' => {
                    self.comment(false);
                    continue;
                }
                b'<' if next == b'#' => {
                    self.comment(true);
                    continue;
                }
                _ => {}
            }

            if pending_assignment {
                self.sink.open(Part::AssignedValue, start);
                assignments += 1;
                pending_assignment = false;
            }
            continued = false;
            let mut after = if position == Argument {
                Argument
            } else {
                Expression
            };
            match b {
                b'$' if next == b'(' => self.group(Group::Subexpression, depth),
                b'@' if next == b'(' => self.group(Group::Array, depth),
                b'@' if next == b'{' => self.group(Group::Hashtable, depth),
                b'@' if matches!(next, b'"' | b'\'') && self.here_opens() => {
                    self.string(true, depth)
                }
                b'$' | b'@' => self.variable(false),
                b'\'' | b'"' => self.string(false, depth),
                b'`' => {
                    self.escape();
                    after = position;
                }
                b'(' if position == Position::Parameters => self.group(Group::Parameters, depth),
                b'(' => self.group(Group::Parens, depth),
                b'{' => self.group(Group::Block, depth),
                b'[' => self.bracket(depth),
                b'|' | b'&' if next == b => {
                    self.emit(Part::Terminator, start + 2);
                    after = Command;
                    continued = true;
                }
                b'|' | b'&' => {
                    self.single(Part::Operator(if b == b'|' {
                        Operator::Pipe
                    } else {
                        Operator::Invoke
                    }));
                    after = Command;
                    continued = true;
                }
                b',' => {
                    self.single(Part::Comma);
                    continued = true;
                }
                b'.' | b'/' | b'\\' | b'~' if position == Command && self.path_start() => {
                    self.command(start);
                    after = Argument;
                }
                b'.' if next == b'.' => self.emit(Part::Operator(Operator::Range), start + 2),
                b'.' if next.is_ascii_whitespace() && position == Command => {
                    self.single(Part::Operator(Operator::Invoke));
                    after = Command;
                }
                b':' if next == b':' => self.member(2),
                b'.' if position == Expression && !next.is_ascii_digit() => self.member(1),
                b'-' if next == b'-' && self.byte(start + 2) == b'%' => {
                    self.emit(Part::StopParsing, start + 3);
                    self.emit(
                        Part::LiteralArgs,
                        self.pos + ascii::line_end(&self.bytes()[self.pos..]),
                    );
                }
                b'-' if next.is_ascii_alphabetic() || next == b'_' || next == b'?' => {
                    let end = if next == b'?' {
                        start + 2
                    } else if position == Argument {
                        self.command_end(start + 1)
                    } else {
                        self.name_end(start + 1)
                    };
                    let name = &self.source[start + 1..end];
                    // The TextMate fallback colors the '-' of an ordinary parameter
                    // as assignment. Preserve the complete argument's identity.
                    let part = words::operator(name).map_or(Part::Parameter, Part::Operator);
                    self.emit(part, end);
                    continued = position != Argument && matches!(part, Part::Operator(_));
                }
                b'<' | b'>' => self.redirect(start),
                b'1'..=b'6' | b'*' if next == b'>' => self.redirect(start + 1),
                b'.' if next.is_ascii_digit() => self.number(),
                b'0'..=b'9' => self.number(),
                b'=' | b'+' | b'-' | b'%' | b'*' | b'/' if b == b'=' || next == b'=' => {
                    self.emit(
                        Part::Operator(Operator::Assignment),
                        start + if b == b'=' { 1 } else { 2 },
                    );
                    pending_assignment = position != Argument
                        && assignments < MAX_DEPTH
                        && !matches!(
                            group,
                            Some(Group::AttributeArgs | Group::Parameters | Group::Hashtable)
                        );
                    after = if position == Argument {
                        Argument
                    } else {
                        Command
                    };
                }
                b'%' | b'?' if position == Command => {
                    self.single(if b == b'%' {
                        Part::ForEachAlias
                    } else {
                        Part::WhereAlias
                    });
                    after = Argument;
                }
                b'+' | b'-' if next == b => {
                    self.emit(Part::Operator(Operator::Increment), start + 2)
                }
                b'+' | b'-' | b'%' | b'*' | b'/' => {
                    self.single(Part::Operator(Operator::Arithmetic));
                    continued = position != Argument;
                }
                b'!' => self.single(Part::Operator(Operator::Negation)),
                b'A'..=b'Z' | b'a'..=b'z' | b'_' | 128.. => {
                    after = self.word(position, group);
                }
                _ => self.pos += 1,
            }
            debug_assert!(self.pos > start);
            last = self.pos;
            position = after;
        }
        for _ in 0..assignments {
            self.sink.close(last);
        }
    }

    // Mismatched closers are left for an enclosing group. At the depth
    // limit, consume the opener but keep scanning in the current frame.
    fn group(&mut self, group: Group, depth: u8) {
        use Group::*;
        let (sigil, open, end, close) = match group {
            Array => (
                Some(Part::ArraySigil),
                Part::OpenParen,
                b')',
                Part::CloseParen,
            ),
            Subexpression => (
                Some(Part::SubexpressionSigil),
                Part::OpenParen,
                b')',
                Part::CloseParen,
            ),
            Interpolation => (
                Some(Part::InterpolationSigil),
                Part::InterpolationBegin,
                b')',
                Part::InterpolationEnd,
            ),
            Hashtable => (
                Some(Part::HashSigil),
                Part::OpenBrace,
                b'}',
                Part::CloseBrace,
            ),
            Block => (None, Part::OpenBrace, b'}', Part::CloseBrace),
            Parens | Parameters | AttributeArgs => (None, Part::OpenParen, b')', Part::CloseParen),
            Index => (None, Part::OpenBracket, b']', Part::CloseBracket),
        };
        self.sink.open(Part::Group(group), self.pos);
        if let Some(sigil) = sigil {
            self.single(sigil);
        }
        self.single(open);
        if depth < MAX_DEPTH {
            if group == Interpolation {
                self.sink.open(Part::InterpolationBody, self.pos);
            }
            self.code(Some(group), depth + 1);
            if group == Interpolation {
                self.sink.close(self.pos);
            }
            if self.byte(self.pos) == end {
                self.single(close);
            }
        }
        self.sink.close(self.pos);
    }

    fn comment(&mut self, block: bool) {
        let start = self.pos;
        if !block {
            let end = start + ascii::line_end(&self.bytes()[start..]);
            self.sink.token(Part::LineComment, start..end);
            self.sink.token(Part::LineMarker, start..start + 1);
            self.requires(start + 1, end);
            self.pos = end;
            return;
        }
        let close = memchr::memmem::find(&self.bytes()[start + 2..], b"#>");
        let end = close.map_or(self.source.len(), |at| start + at + 4);
        self.sink.token(Part::BlockComment, start..end);
        self.sink.token(Part::CommentBegin, start..start + 2);
        if close.is_some() {
            self.sink.token(Part::CommentEnd, end - 2..end);
        }
        self.pos = end;
    }

    fn redirect(&mut self, arrow: usize) {
        let end = match self.byte(arrow + 1) {
            b'&' if matches!(self.byte(arrow + 2), b'1' | b'2') => arrow + 3,
            b'>' if self.byte(arrow) == b'>' => arrow + 2,
            _ => arrow + 1,
        };
        self.emit(Part::Operator(Operator::Redirect), end);
    }

    fn requires(&mut self, start: usize, end: usize) {
        let separator = start + "requires".len();
        if separator >= end
            || !matches!(self.byte(separator), b' ' | b'\t')
            || !self.bytes()[start..separator].eq_ignore_ascii_case(b"requires")
        {
            return;
        }
        self.sink.token(Part::Requires, start..end);
        let mut at = separator + 1;
        self.sink.token(Part::RequiresKeyword, start..at);
        while at < end {
            let flag = self.byte(at) == b'-';
            let name = at + usize::from(flag);
            let next = self.dotted_name(name);
            if next == name {
                at = ascii::next_char(self.source, at);
                continue;
            }
            self.sink.token(
                if flag {
                    Part::DirectiveKind
                } else {
                    Part::Parameter
                },
                at..next,
            );
            at = next;
        }
    }

    fn name_end(&self, mut at: usize) -> usize {
        loop {
            at += ascii::word_len(&self.bytes()[at..]);
            if self.byte(at) < 128 {
                return at;
            }
            let c = self.source[at..].chars().next().unwrap();
            if !c.is_alphanumeric() {
                return at;
            }
            at += c.len_utf8();
        }
    }

    fn command_end(&self, start: usize) -> usize {
        let mut end = self.name_end(start);
        while self.byte(end) == b'-' {
            end = self.name_end(end + 1);
        }
        end
    }

    fn dotted_name(&self, start: usize) -> usize {
        let mut end = self.name_end(start);
        while self.byte(end) == b'.' {
            end = self.name_end(end + 1);
        }
        end
    }

    fn path_start(&self) -> bool {
        let path = &self.bytes()[self.pos..];
        match path {
            [b'.' | b'~', b'/' | b'\\', ..] | [b'.', b'.', b'/' | b'\\', ..] => true,
            [b'/' | b'\\', b, ..] => !b.is_ascii_whitespace(),
            _ => false,
        }
    }

    // Keep dotted executables, paths, and module-qualified cmdlets together.
    fn command(&mut self, mut end: usize) {
        let start = self.pos;
        let mut leaf = start;
        while matches!(self.byte(end), b'.' | b'/' | b'\\' | b'~' | b':' | b'#') {
            if matches!(self.byte(end), b'/' | b'\\') {
                leaf = end + 1;
            }
            end = self.command_end(end + 1);
        }
        self.emit(Part::Command, end);
        if words::cmdlet(&self.source[leaf..end]) {
            self.sink.token(Part::Cmdlet, leaf..end);
        }
    }

    fn word(&mut self, position: Position, group: Option<Group>) -> Position {
        use Position::{Argument, Command, Expression};
        let start = self.pos;
        let end = self.command_end(start);
        if end == start {
            self.pos = ascii::next_char(self.source, start);
            return position;
        }
        let word = &self.source[start..end];
        if group == Some(Group::Hashtable) && position == Command {
            let equals = self.spaces(end);
            if self.byte(equals) == b'=' {
                self.pos = self.spaces(equals + 1);
                self.sink.token(Part::HashAssignment, start..self.pos);
                self.sink.token(Part::HashKey, start..end);
                self.sink
                    .token(Part::Operator(Operator::Assignment), equals..equals + 1);
                return Command;
            }
        }
        if group == Some(Group::AttributeArgs) {
            self.emit(Part::AttributeArg, end);
            return Expression;
        }
        if position == Argument {
            self.pos = end;
            while self.byte(self.pos) == b'#' {
                self.pos = self.command_end(self.pos + 1);
            }
            return Argument;
        }
        match words::keyword(word) {
            Some(Part::Declaration) => {
                let class = word.eq_ignore_ascii_case("class") || word.eq_ignore_ascii_case("enum");
                self.declaration(end, class);
                if class {
                    Expression
                } else {
                    Position::Parameters
                }
            }
            Some(Part::Using) => {
                self.using_directive(end);
                Expression
            }
            Some(keyword) => {
                self.emit(keyword, end);
                if word.eq_ignore_ascii_case("param") {
                    Position::Parameters
                } else if word.eq_ignore_ascii_case("return")
                    || word.eq_ignore_ascii_case("throw")
                    || word.eq_ignore_ascii_case("in")
                {
                    Command
                } else {
                    Expression
                }
            }
            None if position == Command => {
                self.command(end);
                Argument
            }
            None => {
                self.pos = end;
                Expression
            }
        }
    }

    fn using_directive(&mut self, end: usize) {
        self.emit(Part::Using, end);
        let kind = self.spaces(end);
        let kind_end = self.name_end(kind);
        if matches!(
            ascii::lowercase(&self.source[kind..kind_end], &mut [0; 9]),
            Some("module" | "namespace" | "assembly")
        ) {
            self.sink.token(Part::DirectiveKind, kind..kind_end);
            self.pos = self.spaces(kind_end);
            self.emit(Part::Parameter, self.dotted_name(self.pos));
        }
    }

    fn declaration(&mut self, keyword_end: usize, class: bool) {
        let start = self.pos;
        let mut name = self.spaces(keyword_end);
        let mut end = self.command_end(name);
        if class {
            self.emit(Part::Declaration, keyword_end);
            self.sink.token(Part::ClassName, name..end);
            self.pos = end;
            return;
        }
        let scope = name..end;
        let scoped = self.byte(end) == b':' && words::scope(&self.source[scope.clone()]);
        if scoped {
            name = end + 1;
            end = self.command_end(name);
        }
        while self.byte(end) == b'.' {
            end = self.command_end(end + 1);
        }
        let mut leading = start;
        while leading > 0 && matches!(self.byte(leading - 1), b' ' | b'\t') {
            leading -= 1;
        }
        let header = if leading == 0 || matches!(self.byte(leading - 1), b'\r' | b'\n') {
            leading
        } else {
            start
        };
        self.sink.token(Part::FunctionHeader, header..end);
        self.emit(Part::Declaration, keyword_end);
        self.sink.token(Part::FunctionPath, scope.start..end);
        if scoped {
            self.sink.token(Part::Scope, scope);
        }
        self.sink.token(Part::FunctionName, name..end);
        self.pos = end;
    }

    fn member(&mut self, prefix: usize) {
        self.pos += prefix;
        let end = self.name_end(self.pos);
        let role = if self.byte(end) == b'(' {
            Part::Method
        } else {
            Part::Member
        };
        self.emit(role, end);
    }

    fn bracket(&mut self, depth: u8) {
        let start = self.spaces(self.pos + 1);
        let first = self.byte(start);
        if !first.is_ascii_alphabetic() && first < 128 {
            self.group(Group::Index, depth);
            return;
        }
        let end = self.name_end(start);
        if words::attribute(&self.source[start..end]) {
            self.sink.open(Part::Attribute, self.pos);
            self.single(Part::OpenBracket);
            self.sink.token(Part::AttributeName, start..end);
            self.pos = self.spaces(end);
            if self.byte(self.pos) == b'(' {
                self.group(Group::AttributeArgs, depth);
            }
            self.pos = self.spaces(self.pos);
            if self.byte(self.pos) == b']' {
                self.single(Part::CloseBracket);
            }
            self.sink.close(self.pos);
            return;
        }
        self.type_arguments(depth);
    }

    // A type_spec includes array dimensions and generic type arguments.
    // TextMate gives only the name itself storage.type.
    fn type_arguments(&mut self, depth: u8) {
        self.single(Part::OpenBracket);
        loop {
            self.pos = self.spaces(self.pos);
            let start = self.pos;
            let mut end = self.name_end(start);
            if end > start {
                while matches!(self.byte(end), b'.' | b'+') {
                    end = self.name_end(end + 1);
                }
                self.sink.open(Part::TypeSpec, start);
                self.emit(Part::TypeName, end);
                if self.byte(self.pos) == b'[' && depth < MAX_DEPTH {
                    self.type_arguments(depth + 1);
                }
                self.sink.close(self.pos);
            }
            self.pos = self.spaces(self.pos);
            if self.byte(self.pos) != b',' {
                break;
            }
            self.single(Part::Comma);
        }
        if self.byte(self.pos) == b']' {
            self.single(Part::CloseBracket);
        }
    }
}
