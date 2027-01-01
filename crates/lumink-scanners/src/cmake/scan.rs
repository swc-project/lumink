use memchr::{memchr, memchr3};

use super::{CMake, Command, Part, Reference};
use crate::{ascii, projection::Sink};

const MAX_EXPANSIONS: u8 = 48;

pub(super) fn scan<'s>(_: CMake, source: &'s str, sink: &mut impl Sink<Part<'s>>) {
    let mut scanner = Scanner {
        source,
        sink,
        at: usize::from(source.starts_with('\u{feff}')) * '\u{feff}'.len_utf8(),
    };
    scanner.document();
}

struct Scanner<'s, 'out, S> {
    source: &'s str,
    sink: &'out mut S,
    at: usize,
}

impl<'s, S: Sink<Part<'s>>> Scanner<'s, '_, S> {
    #[inline]
    fn rest(&self) -> &'s [u8] {
        &self.source.as_bytes()[self.at..]
    }

    #[inline]
    fn take(&mut self, part: Part<'s>, len: usize) {
        self.sink.token(part, self.at..self.at + len);
        self.at += len;
    }

    fn document(&mut self) {
        let mut depth = 0usize;
        let mut command = Command::Other;
        let mut first = false;
        while let Some(&byte) = self.rest().first() {
            match byte {
                b' ' | b'\t' => self.at += ascii::skip_spaces(self.rest()),
                b'\r' | b'\n' => self.at += 1,
                b'#' => self.comment(),
                b'(' => {
                    depth += 1;
                    self.take(Part::Open(Command::Other), 1);
                }
                b')' => {
                    self.take(
                        Part::Close(if depth == 1 { command } else { Command::Other }),
                        1,
                    );
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        first = false;
                        command = Command::Other;
                    }
                }
                _ => {
                    if depth == 0
                        && (byte.is_ascii_alphabetic() || byte == b'_')
                        && let Some(call) = self.command()
                    {
                        depth = 1;
                        first = true;
                        command = call;
                        continue;
                    }
                    let definition = first && command == Command::Definition;
                    if definition {
                        self.sink.open(Part::Definition, self.at);
                    }
                    match byte {
                        b'"' => self.quoted(),
                        b'[' if self.bracket(false) => {}
                        _ => self.unquoted(command, first),
                    }
                    if definition {
                        self.sink.close(self.at);
                    }
                    first = false;
                }
            }
        }
    }

    // A command is an identifier followed by optional horizontal space and
    // a left parenthesis. Inner parentheses group arguments, never commands.
    fn command(&mut self) -> Option<Command> {
        let bytes = self.rest();
        let len = ascii::word_len(bytes);
        let open = len + ascii::skip_spaces(&bytes[len..]);
        if bytes.get(open) != Some(&b'(') {
            return None;
        }
        let name = self.at..self.at + len;
        let cmd = Command::parse(&self.source[name.clone()]);
        self.sink.token(Part::Command(cmd), name.clone());
        // In NeoCMake a normal invocation and its identifier both match
        // even when a more specific command rule also applies.
        if !matches!(
            cmd,
            Command::Condition
                | Command::Else
                | Command::While
                | Command::Foreach
                | Command::EndLoop
                | Command::Definition
                | Command::EndDefinition
                | Command::Block
        ) {
            self.sink.token(Part::Invocation, name.clone());
            self.sink.token(Part::Identifier, name);
        }
        self.at += open;
        self.take(Part::Open(cmd), 1);
        Some(cmd)
    }

    fn comment(&mut self) {
        if self.bracket(true) {
            return;
        }
        let end = self.at + ascii::line_end(self.rest());
        self.sink.token(Part::LineComment, self.at..end);
        if self.at + 1 < end {
            self.sink.token(Part::CommentBody, self.at + 1..end);
        }
        self.at = end;
    }

    // Test a close only at ']'. On a mismatch the first non-'=' byte may
    // itself start the next candidate. No delimiter buffer or length limit.
    fn bracket(&mut self, comment: bool) -> bool {
        let bytes = self.rest();
        let open = usize::from(comment);
        if bytes.get(open) != Some(&b'[') {
            return false;
        }
        let mut last = open + 1;
        while bytes.get(last) == Some(&b'=') {
            last += 1;
        }
        if bytes.get(last) != Some(&b'[') {
            return false;
        }
        let (parent, begin, end) = if comment {
            (Part::BracketComment, Part::CommentOpen, Part::CommentClose)
        } else {
            (Part::BracketArgument, Part::StringOpen, Part::StringClose)
        };
        let width = last - open + 1;
        let mut pos = last + 1;
        let mut close = bytes.len();
        while let Some(delta) = memchr(b']', &bytes[pos..]) {
            let candidate = pos + delta;
            pos = candidate + 1;
            while bytes.get(pos) == Some(&b'=') {
                pos += 1;
            }
            if bytes.get(pos) == Some(&b']') && pos + 1 - candidate == width {
                close = candidate;
                break;
            }
        }
        let body_end = self.at + close;
        let after = body_end + if close < bytes.len() { width } else { 0 };
        self.sink.token(parent, self.at..after);
        self.take(begin, last + 1);
        if !comment {
            let body = self.source[self.at..body_end].trim_start();
            if !body.is_empty() {
                self.sink
                    .token(Part::BracketBody, body_end - body.len()..body_end);
            }
        }
        if body_end < after {
            self.sink.token(end, body_end..after);
        }
        self.at = after;
        true
    }

    fn quoted(&mut self) {
        self.sink.open(Part::Quoted, self.at);
        self.at += 1;
        while let Some(offset) = memchr3(b'"', b'\\', b'$', self.rest()) {
            self.at += offset;
            match self.rest()[0] {
                b'\\' => self.escape(),
                b'$' => self.expansion(0, true),
                _ => {
                    self.at += 1;
                    self.sink.close(self.at);
                    return;
                }
            }
        }
        self.at = self.source.len();
        self.sink.close(self.at);
    }

    // In cmake-language(7) a bare semicolon is list content. Only the
    // backslash form is an escape, including inside quoted arguments.
    fn unquoted(&mut self, cmd: Command, first: bool) {
        let start = self.at;
        let mut chunk = start;
        while let Some(&byte) = self.rest().first() {
            match byte {
                b' ' | b'\t' | b'\r' | b'\n' | b'(' | b')' | b'"' | b'#' => break,
                b'$' if self.rest().starts_with(b"$(") => {
                    // Legacy make-style names are part of one literal argument.
                    let close = 2 + ascii::word_len(&self.rest()[2..]);
                    if self.rest().get(close) == Some(&b')') {
                        self.at += close + 1;
                    } else {
                        self.at += 1;
                    }
                }
                b'\\' | b'$' => {
                    self.text(cmd, chunk);
                    if byte == b'\\' {
                        self.escape();
                    } else {
                        self.expansion(0, false);
                    }
                    chunk = self.at;
                }
                _ => self.at += 1,
            }
        }
        if chunk == start {
            let text = &self.source[start..self.at];
            self.sink
                .token(Part::Argument(cmd, text, first), start..self.at);
            // These options also occur in a second keyword group.
            if matches!(
                text,
                "EXCLUDE_FROM_ALL" | "CONFIG" | "FATAL_ERROR" | "APPEND" | "RENAME"
            ) {
                self.sink.token(Part::OptionKeyword, start..self.at);
            }
        } else {
            self.text(cmd, chunk);
        }
    }

    fn text(&mut self, cmd: Command, start: usize) {
        if self.at > start {
            self.sink.token(Part::Text(cmd), start..self.at);
        }
    }

    fn escape(&mut self) {
        let start = self.at;
        self.at += 1;
        self.at = if self.rest().starts_with(b"\r\n") {
            self.at + 2
        } else {
            ascii::next_char(self.source, self.at)
        };
        self.sink.token(Part::Escape, start..self.at);
    }

    // Both forms can appear within a single quoted or unquoted argument.
    // At the nesting limit consume the dollar literally and keep moving.
    fn expansion(&mut self, depth: u8, quoted: bool) {
        if depth < MAX_EXPANSIONS {
            match self.rest() {
                [b'$', b'{', ..] => return self.variable(Reference::Normal, 2, depth + 1),
                [b'$', b'<', ..] => return self.generator(depth + 1, quoted),
                bytes if bytes.starts_with(b"$ENV{") => {
                    return self.variable(Reference::Env, 5, depth + 1);
                }
                bytes if bytes.starts_with(b"$CACHE{") => {
                    return self.variable(Reference::Cache, 7, depth + 1);
                }
                _ => {}
            }
        }
        self.take(Part::Special, 1);
    }

    fn variable(&mut self, form: Reference, width: usize, depth: u8) {
        self.sink.open(Part::Variable(form), self.at);
        if matches!(form, Reference::Normal) {
            self.sink
                .token(Part::VariableBegin, self.at..self.at + width);
        }
        self.take(Part::Special, 1);
        self.at += width - 2;
        self.take(Part::Special, 1);
        let start = self.at;
        self.sink.open(Part::VariableName, start);
        let mut simple = true;
        while let Some(&byte) = self.rest().first() {
            match byte {
                b'}' | b'"' | b'(' | b')' | b'#' | b'>' | b' ' | b'\t' | b'\r' | b'\n' => break,
                b'$' => {
                    simple = false;
                    self.expansion(depth, false);
                }
                b'\\' => {
                    simple = false;
                    self.escape();
                }
                _ => self.at += 1,
            }
        }
        if simple && self.at > start {
            self.sink.token(
                Part::VariableWord(form, &self.source[start..self.at]),
                start..self.at,
            );
        }
        self.sink.close(self.at);
        if self.rest().first() == Some(&b'}') {
            if matches!(form, Reference::Normal) {
                self.sink.token(Part::VariableEnd, self.at..self.at + 1);
            }
            self.take(Part::Special, 1);
        }
        self.sink.close(self.at);
    }

    fn generator(&mut self, depth: u8, quoted: bool) {
        self.sink.open(Part::Generator, self.at);
        self.sink.token(Part::GeneratorBegin, self.at..self.at + 2);
        self.take(Part::Special, 1);
        self.at += 1;
        while let Some(&byte) = self.rest().first() {
            match byte {
                b'>' => {
                    self.take(Part::GeneratorEnd, 1);
                    break;
                }
                b'"' => break,
                b' ' | b'\t' | b'\r' | b'\n' | b'#' | b'(' | b')' if !quoted => break,
                b'\\' => self.escape(),
                b'$' => self.expansion(depth, quoted),
                b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                    self.take(Part::GeneratorWord, ascii::word_len(self.rest()));
                }
                _ => self.at += 1,
            }
        }
        self.sink.close(self.at);
    }
}
