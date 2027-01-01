//! Command position is the start of a list item, not the start of every
//! word. Parse one simple command up to a real separator, letting quoted
//! words and substitutions consume their own internal separators.

mod bats;
mod expression;
mod ksh;
mod redirect;
mod session;
mod word;

use super::{Control, Modifier, Part, Quote, ShellDialect, Substitution, Variable};
use crate::{ascii, projection::Sink};
use redirect::HereDoc;
use word::Word;

pub(super) fn scan(shell: ShellDialect, source: &str, sink: &mut impl Sink<Part>) {
    let start = usize::from(source.starts_with('\u{feff}')) * '\u{feff}'.len_utf8();
    if shell == ShellDialect::ShellSession {
        session::scan(source, start, sink);
        return;
    }
    commands(shell, source, start, sink);
}

fn commands(shell: ShellDialect, source: &str, start: usize, sink: &mut impl Sink<Part>) {
    let mut scanner = Scanner {
        shell,
        source,
        sink,
        pos: start,
        depth: 0,
    };
    scanner.commands(None);
}

struct Scanner<'src, 'out, S> {
    shell: ShellDialect,
    source: &'src str,
    sink: &'out mut S,
    pos: usize,
    depth: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Block {
    If,
    ScopedLoop,
    For,
    CasePattern,
    CaseBody,
}

// Recursion is limited to syntax that can contain itself, such as command
// substitutions inside double quotes. Control flow uses an explicit stack.
const MAX_DEPTH: usize = 48;

impl Variable {
    fn named(shell: ShellDialect, name: &str) -> Self {
        if shell == ShellDialect::Bats && bats::fixture(name) {
            Self::Bats
        } else {
            Self::Name
        }
    }
}

fn separator(b: u8) -> bool {
    matches!(
        b,
        b' ' | b'\t' | b'\n' | b'\r' | b'|' | b'&' | b';' | b'<' | b'>' | b'(' | b')'
    )
}

impl<'src, S: Sink<Part>> Scanner<'src, '_, S> {
    fn rest(&self) -> &'src [u8] {
        &self.source.as_bytes()[self.pos..]
    }

    fn peek(&self) -> Option<u8> {
        self.rest().first().copied()
    }

    fn starts(&self, pat: &[u8]) -> bool {
        self.rest().starts_with(pat)
    }

    fn boundary(&self, n: usize) -> bool {
        self.rest().get(n).is_none_or(|&c| separator(c))
    }

    fn skip_spaces(&mut self) {
        self.pos += ascii::skip_spaces(self.rest());
    }

    fn skip_newline(&mut self) {
        self.pos += if self.starts(b"\r\n") { 2 } else { 1 };
    }

    fn bump(&mut self) {
        self.pos = ascii::next_char(self.source, self.pos);
    }

    fn take(&mut self, part: Part, n: usize) {
        self.sink.token(part, self.pos..self.pos + n);
        self.pos += n;
    }

    fn open(&mut self, part: Part) {
        self.sink.open(part, self.pos);
    }

    fn close(&mut self) {
        self.sink.close(self.pos);
    }

    fn extended(&self) -> bool {
        self.shell != ShellDialect::Sh
    }

    fn head(&self) -> &'src str {
        let n = ascii::word_len(self.rest());
        if self.boundary(n) {
            &self.source[self.pos..self.pos + n]
        } else {
            ""
        }
    }

    fn commands(&mut self, stop: Option<u8>) {
        let mut documents = Vec::new();
        let mut blocks = Vec::new();
        loop {
            let gap = self.pos;
            self.skip_spaces();
            let Some(b) = self.peek() else { break };
            let start = self.pos;
            if matches!(b, b'\r' | b'\n') {
                self.skip_newline();
                self.documents(&mut documents);
                continue;
            }
            if b == b'#' {
                self.comment();
                continue;
            }
            let head = self.head();
            // A case arm ends its pattern in ')' even inside a $(...) body.
            if let Some(block @ Block::CasePattern) = blocks.last_mut()
                && head != "esac"
            {
                *block = Block::CaseBody;
                self.case_pattern(gap);
                self.open(Part::CaseBody);
                continue;
            }
            if Some(b) == stop && (b != b'}' || self.shell == ShellDialect::Ksh || self.boundary(1))
            {
                break;
            }

            match b {
                b';' if self.starts(b";;") || (self.extended() && self.starts(b";&")) => {
                    self.take(Part::CaseEnd, if self.starts(b";;&") { 3 } else { 2 });
                    if let Some(block @ Block::CaseBody) = blocks.last_mut() {
                        self.close();
                        *block = Block::CasePattern;
                    }
                }
                b';' => self.take(Part::Semicolon, 1),
                b'|' if self.starts(b"||") => self.take(Part::Or, 2),
                b'|' if self.shell == ShellDialect::Ksh && self.starts(b"|&") => {
                    self.take(Part::Pipe, 1);
                    self.take(Part::Background, 1);
                }
                b'|' => self.take(
                    Part::Pipe,
                    1 + usize::from(self.extended() && self.starts(b"|&")),
                ),
                b'&' if self.starts(b"&&") => self.take(Part::And, 2),
                b'&' if !self.extended() || !self.starts(b"&>") => self.take(Part::Background, 1),
                b'!' if self.boundary(1) => self.take(Part::Operator, 1),
                b'(' if self.extended() && self.starts(b"((") => {
                    self.sink.open(Part::Statement, gap);
                    self.arithmetic(false);
                    self.skip_spaces();
                    self.close();
                }
                b'(' => self.group(Part::Parens, Part::Paren, b')'),
                b'{' if self.boundary(1) => self.group(Part::Group, Part::GroupBrace, b'}'),
                b')' => self.take(Part::Paren, 1),
                b'[' if self.boundary(1) => self.test(1),
                b'[' if self.extended() && self.starts(b"[[") && self.boundary(2) => self.test(2),
                b'@' if self.shell == ShellDialect::Bats
                    && self.starts(b"@test")
                    && self.boundary(5) =>
                {
                    self.test_header();
                }
                b'\\' if self.continuation() => (),
                _ if self.control(head, &mut blocks) => (),
                _ if self.function(head) => (),
                _ => self.simple(
                    head,
                    gap,
                    stop,
                    &mut documents,
                    blocks.last() == Some(&Block::CaseBody),
                ),
            }
            // Unsupported punctuation and incomplete input must always advance.
            if self.pos == start {
                self.bump();
            }
        }
        while let Some(block) = blocks.pop() {
            if block == Block::CaseBody {
                self.close();
            }
            if block != Block::For {
                self.close();
            }
        }
    }

    fn comment(&mut self) {
        let start = self.pos;
        self.pos += ascii::line_end(self.rest());
        let shebang = (start == 0 || self.shell == ShellDialect::Bats)
            && self.source[start..self.pos]
                .strip_prefix("#!")
                .is_some_and(|rest| rest.trim_start_matches([' ', '\t']).starts_with('/'));
        if !shebang || self.shell != ShellDialect::Bats {
            self.sink.token(Part::Comment, start..self.pos);
        }
        if shebang {
            self.sink.token(Part::Shebang, start..self.pos);
            self.sink.token(Part::ShebangMarker, start..start + 2);
        } else {
            self.sink.token(Part::CommentMarker, start..start + 1);
        }
    }

    fn control(&mut self, head: &str, blocks: &mut Vec<Block>) -> bool {
        use Control::*;
        let control = match head {
            "if" => If,
            "then" => Then,
            "elif" => Elif,
            "else" => Else,
            "fi" => Fi,
            "case" => Case,
            "esac" => Esac,
            "do" => Do,
            "done" if blocks.last() == Some(&Block::ScopedLoop) => LoopEnd,
            "done" => Done,
            "while" => While,
            "until" => Until,
            "for" => For,
            "select" if self.extended() => Select,
            "repeat" if self.shell == ShellDialect::Zsh => Repeat,
            "namespace" if self.shell == ShellDialect::Ksh => Namespace,
            _ => return false,
        };
        match control {
            If | While | Until | For | Select | Case if blocks.len() >= MAX_DEPTH => return false,
            If => {
                self.open(Part::IfBlock);
                blocks.push(Block::If);
            }
            While | Until => {
                self.open(Part::WhileBlock);
                blocks.push(Block::ScopedLoop);
            }
            For | Select => {
                self.for_header(control, head.len());
                blocks.push(if control == For {
                    Block::For
                } else {
                    Block::ScopedLoop
                });
                return true;
            }
            Case => {
                self.open(Part::Case);
                blocks.push(Block::CasePattern);
            }
            Esac if blocks.last() == Some(&Block::CaseBody) => self.close(),
            _ => {}
        }
        self.take(Part::Control(control), head.len());
        match (control, blocks.last()) {
            (Fi, Some(Block::If))
            | (LoopEnd, Some(Block::ScopedLoop))
            | (Esac, Some(Block::CasePattern | Block::CaseBody)) => {
                blocks.pop();
                self.close();
            }
            (Done, Some(Block::For)) => {
                blocks.pop();
            }
            (Namespace, _) => {
                self.skip_spaces();
                self.take(Part::AssignName, ascii::word_len(self.rest()));
            }
            (Case, _) => {
                self.skip_spaces();
                self.word(Word::Unquoted, None);
                self.skip_spaces();
                if self.head() == "in" {
                    self.take(Part::Control(In), 2);
                }
            }
            _ => {}
        }
        true
    }

    fn case_pattern(&mut self, gap: usize) {
        if S::SCOPES && self.starts(b"*") {
            let end = 1 + ascii::skip_spaces(&self.rest()[1..]);
            if self.rest().get(end) == Some(&b')') {
                self.take(Part::CaseDefault, end + 1);
                return;
            }
        }
        self.sink.open(Part::CasePattern, gap);
        while let Some(c) = self.peek() {
            match c {
                b')' => {
                    self.take(Part::CaseClose, 1);
                    break;
                }
                b'\r' | b'\n' | b';' => break,
                b' ' | b'\t' => self.skip_spaces(),
                b'|' => self.take(Part::CaseAlternative, 1),
                b'(' => self.take(Part::Paren, 1),
                _ => {
                    let start = self.pos;
                    self.word(Word::Case, None);
                    if self.pos == start {
                        self.bump();
                    }
                }
            }
        }
        self.close();
    }

    fn for_header(&mut self, keyword: Control, len: usize) {
        let after = &self.rest()[len..];
        let arithmetic = self.extended() && after[ascii::skip_spaces(after)..].starts_with(b"((");
        let select = keyword == Control::Select;
        self.open(if select {
            Part::SelectBlock
        } else if arithmetic {
            Part::ForArithmetic
        } else {
            Part::ForHeader
        });
        self.take(Part::Control(keyword), len);
        self.skip_spaces();
        if arithmetic {
            self.arithmetic(false);
        } else {
            self.take(
                if select {
                    Part::SelectName
                } else {
                    Part::ForName
                },
                ascii::word_len(self.rest()),
            );
            self.skip_spaces();
            if self.head() == "in" {
                self.take(Part::Control(Control::In), 2);
                loop {
                    self.skip_spaces();
                    let start = self.pos;
                    if self.peek() == Some(b'#') {
                        break;
                    }
                    self.word(Word::Unquoted, None);
                    if self.pos == start {
                        break;
                    }
                }
            }
        }
        if !select {
            self.close();
        }
    }

    fn function(&mut self, head: &str) -> bool {
        let keyword = self.extended() && head == "function";
        let prefix = if keyword {
            head.len() + ascii::skip_spaces(&self.rest()[head.len()..])
        } else {
            0
        };
        let bytes = &self.rest()[prefix..];
        if !matches!(bytes.first(), Some(b'a'..=b'z' | b'A'..=b'Z' | b'_')) {
            return false;
        }
        let mut n = if !keyword && !head.is_empty() {
            head.len()
        } else {
            ascii::word_len(bytes)
        };
        if self.extended() {
            while matches!(bytes.get(n), Some(b'-' | b'.')) {
                n += 1;
                n += ascii::word_len(&bytes[n..]);
            }
        }
        let tail = &bytes[n..];
        let tail = &tail[ascii::skip_spaces(tail)..];
        let parens =
            tail.starts_with(b"(") && tail.get(1 + ascii::skip_spaces(&tail[1..])) == Some(&b')');
        if !keyword && !parens {
            return false;
        }
        self.open(Part::Function);
        if keyword {
            self.take(Part::FunctionKeyword, head.len());
            self.skip_spaces();
        }
        if self.shell == ShellDialect::Bats && bats::hook(&self.source[self.pos..self.pos + n]) {
            self.take(Part::Hook, n);
        } else {
            self.sink.token(Part::Word, self.pos..self.pos + n);
            self.take(Part::FunctionName, n);
        }
        self.skip_spaces();
        if parens {
            self.take(Part::FunctionParen, 1);
            self.skip_spaces();
            self.take(Part::FunctionParen, 1);
        }
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
        if self.starts(b"{") {
            self.group(Part::FunctionBody, Part::FunctionBrace, b'}');
        }
        self.close();
        true
    }

    fn group(&mut self, part: Part, delimiter: Part, stop: u8) {
        self.open(part);
        self.take(delimiter, 1);
        if self.shell == ShellDialect::Bats && matches!(part, Part::FunctionBody) {
            self.test_marker();
        }
        if self.depth < MAX_DEPTH {
            self.depth += 1;
            self.commands(Some(stop));
            self.depth -= 1;
        }
        if self.peek() == Some(stop) {
            self.take(delimiter, 1);
        }
        self.close();
    }

    fn simple(
        &mut self,
        head: &str,
        gap: usize,
        stop: Option<u8>,
        docs: &mut Vec<HereDoc<'src>>,
        in_case: bool,
    ) {
        let modifier = self.modifier(head);
        let prefix = head.is_empty() && self.assignment_name().is_some();
        let mut statement = false;
        let mut command = false;
        let mut argument = false;
        if let Some(kind) = modifier {
            self.open(Part::Declaration);
            self.take(Part::Modifier(kind), head.len());
        } else if prefix {
            self.open(Part::Assignment);
        } else if in_case {
            self.sink.open(Part::Command, gap);
        } else {
            let after_operator = gap > 0
                && matches!(
                    self.source.as_bytes()[gap - 1],
                    b';' | b'&' | b'|' | b'(' | b'{'
                );
            self.sink
                .open(Part::Statement, if after_operator { gap } else { self.pos });
            self.open(Part::Command);
            statement = true;
        }

        loop {
            let gap = self.pos;
            self.skip_spaces();
            let Some(b) = self.peek() else { break };
            if matches!(b, b'\n' | b'\r') && !docs.is_empty() {
                self.skip_newline();
                self.documents(docs);
                break;
            }
            if b == b'#'
                || Some(b) == stop
                || matches!(b, b'|' | b';' | b'(' | b')' | b'\n' | b'\r')
                || (b == b'&' && (!self.extended() || !self.starts(b"&>")))
            {
                if argument {
                    self.sink.close(gap);
                    argument = false;
                }
                if b == b'#' {
                    self.pos = gap;
                }
                break;
            }
            if b == b'\\' && self.continuation() {
                continue;
            }

            let start = self.pos;
            if !command
                && (prefix || modifier.is_some())
                && let Some(n) = self.assignment_name()
            {
                self.assignment(n, stop, modifier.is_some());
            } else if modifier.is_some() {
                self.word(Word::Declaration, stop);
            } else {
                let redirect = self.redirect_at();
                let flag = command && self.option();
                let is_arg = (command || redirect.is_some()) && !flag;
                if argument && !is_arg {
                    self.sink.close(gap);
                    argument = false;
                } else if !argument && is_arg {
                    self.sink.open(Part::Argument, gap);
                    argument = true;
                }
                if let Some(n) = redirect {
                    self.redirect(n, docs, stop);
                } else if !command {
                    if prefix {
                        self.open(Part::EnvCommand);
                    }
                    self.word(Word::Command, stop);
                    command = true;
                } else if head == "unset" && !flag {
                    self.word(Word::Unset, stop);
                } else {
                    self.word(Word::Argument, stop);
                }
            }
            if self.pos == start {
                break;
            }
        }
        if argument {
            self.close();
        }
        if statement || (prefix && command) {
            self.close();
        }
        self.close();
    }

    fn assignment_name(&self) -> Option<usize> {
        let n = if self.shell == ShellDialect::Ksh {
            ksh::name_len(self.rest())?
        } else {
            if !matches!(self.peek(), Some(b'a'..=b'z' | b'A'..=b'Z' | b'_')) {
                return None;
            }
            ascii::word_len(self.rest())
        };
        let mut tail = &self.rest()[n..];
        if self.extended() && tail.starts_with(b"[") {
            // Restrict lookahead to simple subscripts. Never search past
            // the current word for a missing closing bracket.
            let key = tail[1..]
                .iter()
                .take_while(|&&b| {
                    b.is_ascii_alphanumeric()
                        || matches!(b, b'_' | b'$' | b'@' | b'*' | b'+' | b'-' | b'.')
                })
                .count();
            tail = tail[key + 1..].strip_prefix(b"]")?;
        }
        (tail.starts_with(b"=") || (self.extended() && tail.starts_with(b"+="))).then_some(n)
    }

    fn assignment(&mut self, name: usize, stop: Option<u8>, modified: bool) {
        self.take(self.assignment_part(name), name);
        if self.starts(b"[") {
            self.subscript(true);
        }
        if self.starts(b"+=") {
            self.take(Part::AddAssign, 2);
        } else {
            self.take(Part::Assign, 1);
        }
        if self.shell == ShellDialect::Ksh && self.starts(b"(") && self.compound_assignment() {
            self.group(Part::Parens, Part::Paren, b')');
        } else if self.extended() && self.starts(b"(") {
            self.take(Part::ArrayBracket, 1);
            loop {
                self.skip_spaces();
                if self.starts(b"#") {
                    self.comment();
                    continue;
                }
                if matches!(self.peek(), Some(b'\r' | b'\n')) {
                    self.skip_newline();
                    continue;
                }
                let start = self.pos;
                self.word(Word::Unquoted, stop);
                if self.pos == start {
                    break;
                }
            }
            if self.starts(b")") {
                self.take(Part::ArrayBracket, 1);
            }
        } else {
            self.word(
                if modified {
                    Word::DeclarationValue
                } else {
                    Word::Unquoted
                },
                stop,
            );
        }
    }

    fn modifier(&self, head: &str) -> Option<Modifier> {
        match head {
            "export" => Some(Modifier::Export),
            "readonly" => Some(Modifier::Readonly),
            "typeset" if self.extended() => Some(Modifier::Typeset),
            "local" if self.extended() && self.shell != ShellDialect::Ksh => Some(Modifier::Local),
            "declare" if self.extended() && self.shell != ShellDialect::Ksh => {
                Some(Modifier::Declare)
            }
            "compound" | "enum" | "float" | "integer" | "nameref"
                if self.shell == ShellDialect::Ksh =>
            {
                Some(Modifier::KshType)
            }
            _ => None,
        }
    }

    fn assignment_part(&self, len: usize) -> Part {
        if self.shell == ShellDialect::Bats && bats::fixture(&self.source[self.pos..self.pos + len])
        {
            Part::FixtureName
        } else {
            Part::AssignName
        }
    }
}
