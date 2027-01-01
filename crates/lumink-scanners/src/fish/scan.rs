//! Dispatch at command and word boundaries. Substitutions run the command
//! scanner with fresh state, then resume the surrounding word or string.

use memchr::{memchr2, memchr3};
use swc_next_simd::memchr::AsciiByteSet;

use super::{Escape, Fish, Part, Sink, Variable};
use crate::ascii;

// Limit only recursive edges (substitutions and indices), never a command's
// length, number of arguments or number of consecutive indirect expansions.
const MAX_DEPTH: u8 = 32;

pub(super) fn scan(_: Fish, source: &str, sink: &mut impl Sink<Part>) {
    Scanner {
        source,
        at: 0,
        sink,
    }
    .commands(0);
}

struct Scanner<'a, 's, S> {
    source: &'a str,
    at: usize,
    sink: &'s mut S,
}

#[derive(Clone, Copy, PartialEq)]
enum Position {
    Command,
    Argument,
    ForName,
    ForIn,
    Test,
    Target,
    Fragment,
}

impl<'a, S: Sink<Part>> Scanner<'a, '_, S> {
    #[inline]
    fn rest(&self) -> &'a [u8] {
        &self.source.as_bytes()[self.at..]
    }

    #[inline]
    fn take(&mut self, part: Part, len: usize) {
        self.sink.token(part, self.at..self.at + len);
        self.at += len;
    }

    fn commands(&mut self, depth: u8) {
        let mut position = Position::Command;
        loop {
            self.at += ascii::skip_spaces(self.rest());
            let bytes = self.rest();
            match bytes {
                [] => return,
                [b')', ..] if depth != 0 => return,
                [b')' | b'\r' | b'\n', ..] => self.at += 1,
                [b'#', ..] => {
                    let end = self.at + ascii::line_end(bytes);
                    self.sink.token(Part::Comment, self.at..end);
                    self.sink.token(Part::Hash, self.at..self.at + 1);
                    self.at = end;
                }
                [b'\\', b'\r' | b'\n', ..] => {
                    self.escape();
                    continue;
                }
                [b';', ..] => self.take(Part::Semicolon, 1),
                [b'&', b'&', ..] | [b'|', b'|', ..] => self.take(Part::Operator, 2),
                [b'&', b'|', ..] => self.take(Part::Pipe, 2),
                [b'|', ..] => self.take(Part::Pipe, 1),
                [b'&', b'>', ..] => {
                    self.redirect(1, depth);
                    continue;
                }
                [b'&', ..] => self.take(Part::Background, 1),
                _ => {
                    let fd = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
                    if !matches!(bytes.get(fd), Some(b'>' | b'<')) {
                        position = self.word(position, depth);
                        continue;
                    }
                    if !bytes[fd..].starts_with(b">|") {
                        self.redirect(fd, depth);
                        continue;
                    }
                    self.take(Part::Pipe, fd + 2);
                }
            }
            position = Position::Command;
        }
    }

    fn redirect(&mut self, fd: usize, depth: u8) {
        let bytes = self.rest();
        let mut len = fd + 1;
        if matches!(bytes.get(len), Some(b'>' | b'?')) {
            len += 1;
        }
        self.sink.open(Part::Redirect, self.at);
        if bytes.get(len) == Some(&b'&') {
            len += 1;
            if bytes.get(len) == Some(&b'-') {
                len += 1;
            } else {
                len += bytes[len..]
                    .iter()
                    .take_while(|b| b.is_ascii_digit())
                    .count();
            }
            self.take(Part::RedirectMarker, len);
        } else {
            self.take(Part::RedirectMarker, len);
            self.operand(Position::Target, depth);
        }
        self.sink.close(self.at);
    }

    // A redirect or return includes the following argument in Zed. Keep
    // intervening whitespace inside that region only if the argument exists.
    fn operand(&mut self, position: Position, depth: u8) {
        let spaces = ascii::skip_spaces(self.rest());
        let tail = &self.rest()[spaces..];
        if !word_end(tail) && !matches!(tail.first(), Some(b'#' | b'&')) {
            self.at += spaces;
            self.word(position, depth);
        }
    }

    fn word(&mut self, mut position: Position, depth: u8) -> Position {
        const SPECIAL: AsciiByteSet = AsciiByteSet::new(b" \t\r\n;<>|&$\\'\"(){}*");
        const IN_BRACES: AsciiByteSet = SPECIAL.with_bytes(b",");
        let mut braces = 0usize;
        let mut next = match position {
            Position::Test => Position::Test,
            Position::ForName => Position::ForIn,
            _ => Position::Argument,
        };
        while !word_end(self.rest()) {
            let bytes = self.rest();
            match bytes[0] {
                b'"' | b'\'' => self.quoted(bytes[0], depth),
                b'\\' => self.escape(),
                b'$' => self.dollar(false, depth),
                b'(' => self.substitution(false, depth),
                b'*' => self.take(Part::Glob, bytes.iter().take_while(|&&b| b == b'*').count()),
                b'{' => {
                    braces += 1;
                    self.take(Part::Operator, 1);
                }
                b'}' => {
                    braces = braces.saturating_sub(1);
                    self.take(Part::Operator, 1);
                }
                b',' if braces > 0 => self.take(Part::Operator, 1),
                b'~' if position != Position::Fragment => self.take(Part::Operator, 1),
                _ => {
                    let start = self.at;
                    let set = if braces == 0 { &SPECIAL } else { &IN_BRACES };
                    // A single '&' in the middle of a Fish word (often a URL)
                    // stays in the word. Search only the remaining suffix.
                    loop {
                        let tail = &self.rest()[1..];
                        self.at += 1 + set.find(tail).unwrap_or(tail.len());
                        if self.rest().first() != Some(&b'&') || word_end(self.rest()) {
                            break;
                        }
                    }
                    if position == Position::Fragment {
                        self.sink.token(Part::Word, start..self.at);
                    } else if let Some(after) = self.bare(start, position, depth) {
                        next = after;
                    }
                }
            }
            position = Position::Fragment;
        }
        next
    }

    fn bare(&mut self, start: usize, position: Position, depth: u8) -> Option<Position> {
        use Position::{Command, ForIn, ForName, Target, Test};
        let word = &self.source[start..self.at];
        let whole = word_end(self.rest());
        let range = start..self.at;
        if position == ForName {
            return None;
        }
        if position == Command && assignment(word) {
            self.sink.token(Part::Word, range);
            return Some(Command);
        }
        if whole && position == Command {
            return Some(self.command(start, word, depth));
        }

        if whole && position == ForIn && word == "in" {
            self.sink.token(Part::Keyword, range);
            return None;
        }
        let number = whole && decimal(word);
        let part = if number { Part::Number } else { Part::Word };
        self.sink.token(part, range.clone());
        if position == Target {
            self.sink.token(Part::Target, range);
        } else if word.starts_with('-') && word.len() > 1 {
            // A numeric switch such as 'ls -1' has a number capture in Zed
            // but an option scope in TextMate. Don't split a signed float.
            if !number {
                self.sink.token(Part::Constant, range);
            }
            let len = word
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                .count();
            if len > 1 && &word[..len] != "--" && (!number || len == word.len()) {
                self.sink.token(Part::OptionName, start..start + len);
            }
        } else if position == Test && whole && matches!(word, "=" | "!=" | "!") {
            self.sink.token(Part::Constant, range);
        }
        None
    }

    fn command(&mut self, start: usize, word: &str, depth: u8) -> Position {
        use Position::{Argument, Command, ForName, Test};
        let range = start..self.at;
        let (part, next) = match word {
            "if" | "while" | "else" => (Part::Keyword, Command),
            "for" => (Part::Keyword, ForName),
            "function" | "begin" | "end" | "switch" | "case" | "break" | "continue" => {
                (Part::Keyword, Argument)
            }
            "and" | "or" | "not" | "!" => (Part::WordOperator, Command),
            "return" => {
                self.sink.open(Part::Return, start);
                self.sink.token(Part::ReturnWord, range);
                self.operand(Argument, depth);
                self.sink.close(self.at);
                return Argument;
            }
            _ => {
                self.sink.token(Part::Word, range.clone());
                let command = match word {
                    "exit" | "source" | "wait" => Part::ControlCommand,
                    _ => Part::Command,
                };
                self.sink.token(command, range.clone());
                if word == "[" {
                    self.sink.token(Part::Bracket, range);
                }
                return if matches!(word, "test" | "[") {
                    Test
                } else {
                    Argument
                };
            }
        };
        self.sink.token(part, range);
        next
    }

    fn quoted(&mut self, quote: u8, depth: u8) {
        let double = quote == b'"';
        let part = if double {
            Part::DoubleQuoted
        } else {
            Part::SingleQuoted
        };
        self.sink.open(part, self.at);
        self.take(Part::OpenQuote, 1);
        loop {
            let bytes = self.rest();
            let offset = if double {
                memchr3(quote, b'\\', b'$', bytes)
            } else {
                memchr2(quote, b'\\', bytes)
            };
            let Some(offset) = offset else {
                self.at = self.source.len();
                break;
            };
            self.at += offset;
            match bytes[offset] {
                b'$' => self.dollar(true, depth),
                b'\\' => self.quoted_escape(quote),
                _ => {
                    self.take(Part::CloseQuote, 1);
                    break;
                }
            }
        }
        self.sink.close(self.at);
    }

    // Fish doesn't decode unquoted escape syntax in either sort of string.
    // In a double-quoted string only $(...) can start a substitution.
    fn quoted_escape(&mut self, quote: u8) {
        let bytes = self.rest();
        let len = match bytes.get(1).copied() {
            Some(b) if b == quote || b == b'\\' => 2,
            Some(b'$' | b'\r' | b'\n') if quote == b'"' => {
                2 + usize::from(bytes.starts_with(b"\\\r\n"))
            }
            _ => {
                self.at += 1;
                return;
            }
        };
        self.take(Part::Escape(Escape::Quoted), len);
    }

    fn escape(&mut self) {
        let bytes = self.rest();
        let (kind, len) = match bytes.get(1).copied() {
            Some(b'x' | b'X' | b'u' | b'U') => {
                let (kind, limit) = match bytes[1] {
                    b'x' => (Escape::HexAscii, 2),
                    b'X' => (Escape::HexByte, 2),
                    b'u' => (Escape::Unicode16, 4),
                    _ => (Escape::Unicode32, 8),
                };
                let digits = bytes[2..]
                    .iter()
                    .take(limit)
                    .take_while(|b| b.is_ascii_hexdigit())
                    .count();
                if digits == 0 {
                    (Escape::Bare, 2)
                } else {
                    (kind, 2 + digits)
                }
            }
            Some(b'0'..=b'7') => {
                let digits = bytes[1..]
                    .iter()
                    .take(3)
                    .take_while(|&&b| matches!(b, b'0'..=b'7'))
                    .count();
                (Escape::Octal, 1 + digits)
            }
            Some(b'c') if bytes.get(2).is_some_and(u8::is_ascii_alphabetic) => (Escape::Control, 3),
            Some(b'\r') if bytes.get(2) == Some(&b'\n') => (Escape::Bare, 3),
            _ => (
                Escape::Bare,
                ascii::next_char(self.source, self.at + 1) - self.at,
            ),
        };
        self.take(Part::Escape(kind), len);
    }

    fn substitution(&mut self, quoted: bool, depth: u8) {
        let start = self.at;
        let dollar = self.rest()[0] == b'$';
        let len = 1 + usize::from(dollar);
        if depth == MAX_DEPTH {
            self.at += len;
            return;
        }
        self.sink.open(Part::Subshell, start);
        self.take(Part::OpenSubshell, len);
        if dollar {
            self.sink.token(Part::SubshellDollar, start..start + 1);
        }
        self.commands(depth + 1);
        if self.rest().first() == Some(&b')') {
            self.take(Part::CloseSubshell, 1);
        }
        self.sink.close(self.at);
        if !quoted && self.rest().first() == Some(&b'[') {
            self.sink.open(Part::OutputSlice, self.at);
            self.index(false, depth + 1);
            self.sink.close(self.at);
        }
    }

    fn dollar(&mut self, quoted: bool, depth: u8) {
        if self.rest().starts_with(b"$(") {
            self.substitution(quoted, depth);
            return;
        }
        let start = self.at;
        self.at += self.rest().iter().take_while(|&&b| b == b'$').count();
        let name = self.at;
        self.at += name_len(&self.source[name..]);
        if name == self.at {
            return;
        }
        let kind = variable(&self.source[name..self.at]);
        self.sink.open(Part::Variable(kind), start);
        for dollar in start..name {
            if dollar > start {
                self.sink.token(Part::Indirect, dollar..self.at);
            }
            self.sink.token(Part::Dollar, dollar..dollar + 1);
        }
        if depth < MAX_DEPTH && self.rest().first() == Some(&b'[') {
            self.sink.token(Part::SlicedName(kind), name..self.at);
            while self.rest().first() == Some(&b'[') {
                self.sink.open(Part::Slice { quoted }, self.at);
                self.index(quoted, depth + 1);
                self.sink.close(self.at);
            }
        }
        self.sink.close(self.at);
    }

    fn index(&mut self, quoted: bool, depth: u8) {
        self.take(Part::OpenSlice, 1);
        loop {
            match self.rest() {
                [] | [b'\r' | b'\n' | b';' | b')' | b'|' | b'&' | b'<' | b'>', ..] => return,
                [b']', ..] => {
                    self.take(Part::CloseSlice, 1);
                    return;
                }
                [b'$', ..] => self.dollar(quoted, depth),
                [b'(', ..] if !quoted => self.substitution(false, depth),
                [b'"', ..] if quoted => return,
                [quote @ (b'\'' | b'"'), ..] => self.quoted(*quote, depth),
                [b'\\', ..] if quoted => self.quoted_escape(b'"'),
                [b'\\', ..] => self.escape(),
                [b'0'..=b'9', ..] | [b'+' | b'-', b'0'..=b'9', ..] => {
                    let start = self.at;
                    self.at += 1;
                    self.at += self
                        .rest()
                        .iter()
                        .take_while(|b| b.is_ascii_digit())
                        .count();
                    self.sink.token(Part::Number, start..self.at);
                }
                _ => self.at = ascii::next_char(self.source, self.at),
            }
        }
    }
}

fn word_end(bytes: &[u8]) -> bool {
    matches!(
        bytes,
        [] | [
            b' ' | b'\t' | b'\r' | b'\n' | b';' | b'<' | b'>' | b'|' | b')',
            ..
        ] | [b'&']
            | [
                b'&',
                b' ' | b'\t' | b'\r' | b'\n' | b';' | b'&' | b'>' | b'|' | b')',
                ..
            ]
    )
}

fn name_len(text: &str) -> usize {
    let mut len = ascii::word_len(text.as_bytes());
    while let Some(c) = text[len..].chars().next() {
        if c.is_ascii() || !c.is_alphanumeric() {
            break;
        }
        len += c.len_utf8();
        len += ascii::word_len(&text.as_bytes()[len..]);
    }
    len
}

fn assignment(text: &str) -> bool {
    text.split_once('=')
        .is_some_and(|(name, _)| !name.is_empty() && name_len(name) == name.len())
}

fn decimal(text: &str) -> bool {
    let text = text.strip_prefix(['-', '+']).unwrap_or(text);
    if !text.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        return false;
    }
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    match text.split_once('.') {
        Some((int, frac)) => digits(int) && digits(frac),
        None => digits(text),
    }
}

fn variable(name: &str) -> Variable {
    match name {
        "argv" | "CMD_DURATION" | "COLUMNS" | "fish_bind_mode" | "fish_complete_path"
        | "fish_function_path" | "fish_greeting" | "fish_key_bindings" | "fish_pid"
        | "FISH_VERSION" | "history" | "hostname" | "IFS" | "LINES" | "pipestatus" | "status"
        | "umask" | "version" => Variable::Builtin,
        _ if name.starts_with("fish_color_")
            || name.starts_with("fish_pager_color_")
            || name.starts_with("fish_prompt_hg_status_") =>
        {
            Variable::Builtin
        }
        _ => Variable::Other,
    }
}
