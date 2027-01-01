//! A normal recipe executes one command at a time. A script recipe keeps
//! command state across physical lines (including heredocs and quoted text).

use std::ops::Range;

use super::{Interpreter, Mode, Part, Scanner, Sink, ascii};
use crate::shell::{
    self, Edit,
    ShellDialect::{Bash, Sh, Zsh},
};
use memchr::memchr3;

impl Interpreter {
    // Only a literal program name is statically knowable. Keep other script
    // bodies opaque instead of treating Python or Ruby source as shell code.
    pub(super) fn literal(text: &str) -> Option<Self> {
        let mut rest = text.strip_prefix(['[', '(', ':'])?;
        loop {
            rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == ',');
            let quote = rest.chars().next()?;
            if !matches!(quote, '\'' | '"') {
                return None;
            }
            let (word, tail) = rest[1..].split_once(quote)?;
            if let Some(language) = Self::command(word) {
                return Some(language);
            }
            rest = tail;
        }
    }

    fn command(text: &str) -> Option<Self> {
        for word in text.split_ascii_whitespace() {
            let program = word.rsplit(['/', '\\']).next()?;
            if word.starts_with('-') || word.contains('=') || program == "env" {
                continue;
            }
            return Some(match program.strip_suffix(".exe").unwrap_or(program) {
                "bash" => Self::Shell(Bash),
                "zsh" => Self::Shell(Zsh),
                "sh" | "dash" | "ash" => Self::Shell(Sh),
                "python" | "python3" | "uv" => Self::Python,
                "node" | "nodejs" | "bun" => Self::JavaScript,
                "deno" | "ts" | "tsx" => Self::TypeScript,
                "ruby" => Self::Ruby,
                "perl" => Self::Perl,
                "fish" => Self::Fish,
                "powershell" | "pwsh" => Self::PowerShell,
                _ => Self::Unknown,
            });
        }
        None
    }
}

// Locate holes with the same expression grammar used to emit them. A no-op
// sink avoids buffering a second stream or scanning backticks as commands.
struct Discard;
impl Sink<Part> for Discard {
    const SCOPES: bool = false;

    fn open(&mut self, _: Part, _: usize) {}
    fn token(&mut self, _: Part, _: Range<usize>) {}
    fn close(&mut self, _: usize) {}
}

fn hole(source: &str, start: usize, shell: Interpreter, sink: &mut impl Sink<Part>) -> usize {
    let mut scanner = Scanner::new(source, sink);
    scanner.pos = start;
    scanner.shell = shell;
    scanner.interpolation(0);
    scanner.pos
}

impl<S: Sink<Part>> Scanner<'_, '_, S> {
    pub(super) fn command(&mut self, interpreter: Interpreter, span: Range<usize>, edits: &[Edit]) {
        if span.is_empty() {
            return;
        }
        self.sink.token(Part::Code(interpreter), span.clone());
        let source = self.source;
        let shell = self.shell;
        let emit = |range: Range<usize>, sink: &mut S| {
            hole(&source[..range.end], range.start, shell, sink);
        };
        match interpreter {
            Interpreter::Shell(lang) => {
                shell::script_with(lang, source, span, self.sink, Part::Script, edits, emit);
            }
            _ => {
                for edit in edits {
                    if let Edit::Hole(range) = edit {
                        emit(range.clone(), self.sink);
                    }
                }
            }
        }
    }

    pub(super) fn body(&mut self, mut mode: Mode) {
        let mut indent = "";
        let mut edits = Vec::new();
        while self.pos < self.source.len() {
            let line = self.pos;
            self.skip();
            if self.newline() {
                continue;
            }
            if self.pos == line || self.pos == self.source.len() {
                return;
            }
            if indent.is_empty() {
                indent = &self.source[line..self.pos];
                if let Some(text) = self.rest().strip_prefix("#!") {
                    let end = ascii::line_end(text.as_bytes());
                    mode = Mode::Script(
                        Interpreter::command(&text[..end]).unwrap_or(Interpreter::Unknown),
                    );
                    self.line(Part::Shebang);
                    self.newline();
                    continue;
                }
            } else if !self.source[line..].starts_with(indent) {
                self.pos = line;
                return;
            }
            self.pos = line + indent.len();
            let interpreter = match mode {
                Mode::Script(lang) => lang,
                Mode::Lines => {
                    if self.ignore_comments && self.byte() == b'#' {
                        self.line(Part::Comment);
                        self.newline();
                        continue;
                    }
                    self.prefix();
                    self.shell
                }
            };
            let start = self.pos;
            edits.clear();
            self.command_end(indent, matches!(mode, Mode::Script(_)), &mut edits);
            self.command(interpreter, start..self.pos, &edits);
            self.newline();
        }
    }

    fn prefix(&mut self) {
        let bytes = self.rest().as_bytes();
        let len = match bytes {
            [b'@', b'-', ..] | [b'-', b'@', ..] => 2,
            [b'@' | b'-', ..] => 1,
            _ => return,
        };
        // Zed groups both flags into one operator. TextMate names each flag.
        self.sink.token(Part::LinePrefix, self.pos..self.pos + len);
        for &byte in &bytes[..len] {
            self.take(
                if byte == b'@' {
                    Part::Quiet
                } else {
                    Part::Suppress
                },
                1,
            );
        }
    }

    fn command_end(&mut self, indent: &str, script: bool, edits: &mut Vec<Edit>) {
        while let Some(offset) = memchr3(b'{', b'\r', b'\n', self.rest().as_bytes()) {
            self.pos += offset;
            if self.byte() == b'{' {
                if self.rest().starts_with("{{") {
                    let start = self.pos;
                    self.pos = hole(self.source, start, Interpreter::Unknown, &mut Discard);
                    edits.push(Edit::Hole(start..self.pos));
                } else {
                    self.pos += 1;
                }
                continue;
            }
            if !script && !self.source[..self.pos].ends_with('\\') {
                return;
            }
            let end = self.pos;
            self.newline();
            if self.rest().starts_with(indent) {
                edits.push(Edit::Strip(self.pos..self.pos + indent.len()));
                self.pos += indent.len();
            } else if !self
                .source
                .as_bytes()
                .get(self.pos + ascii::skip_spaces(self.rest().as_bytes()))
                .is_some_and(|c| matches!(c, b'\n' | b'\r'))
            {
                self.pos = end;
                return;
            }
        }
        self.pos = self.source.len();
    }
}
