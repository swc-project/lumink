use std::{collections::HashMap, ops::Range};

use super::{Dockerfile, Part, arguments::Mode};
use crate::{
    ascii,
    projection::Sink,
    shell::{
        self, ShellDialect,
        ShellDialect::{Bash, Ksh, Sh, Zsh},
    },
};

#[derive(Clone, Copy, Eq, PartialEq)]
enum Instruction {
    From,
    Onbuild,
    Healthcheck,
    Run,
    Command,
    Shell,
    Copy,
    Volume,
    User,
    Other,
}

impl Instruction {
    fn parse(word: &str) -> Option<Self> {
        Some(match ascii::lowercase(word, &mut [0; 11])? {
            "from" => Self::From,
            "onbuild" => Self::Onbuild,
            "healthcheck" => Self::Healthcheck,
            "run" => Self::Run,
            "cmd" | "entrypoint" => Self::Command,
            "shell" => Self::Shell,
            "copy" | "add" => Self::Copy,
            "volume" => Self::Volume,
            "user" => Self::User,
            "arg" | "env" | "expose" | "label" | "maintainer" | "stopsignal" | "workdir"
            | "cross_build" => Self::Other,
            _ => return None,
        })
    }
}

pub(super) struct Scanner<'src, 'out, S> {
    pub(super) text: &'src str,
    pub(super) sink: &'out mut S,
    pub(super) escape: u8,
    pub(super) shell: Option<ShellDialect>,
    stage: Option<String>,
    stages: HashMap<String, Option<ShellDialect>>,
}

pub(super) fn scan(_: Dockerfile, text: &str, sink: &mut impl Sink<Part>) {
    let mut scanner = Scanner {
        text,
        sink,
        escape: b'\\',
        shell: Some(Sh),
        stage: None,
        stages: HashMap::new(),
    };
    let mut preamble = true;
    let mut at = usize::from(text.starts_with('\u{feff}')) * '\u{feff}'.len_utf8();
    while at < text.len() {
        let (end, next) = line(text, at);
        let start = at + ascii::skip_spaces(&text.as_bytes()[at..end]);
        if text.as_bytes().get(start) == Some(&b'#') {
            preamble = preamble && scanner.directive(&text[start + 1..end]);
            comment(scanner.sink, at, start, end);
            at = next;
        } else {
            preamble = false;
            if start == end {
                at = next;
                continue;
            }
            let (end, next) = scanner.logical_line(start, end, next);
            at = scanner.instruction(start..end, next);
        }
    }
}

/// Return the physical line end and the start of the following line.
pub(super) fn line(text: &str, start: usize) -> (usize, usize) {
    let end = start + ascii::line_end(&text.as_bytes()[start..]);
    let next = match &text.as_bytes()[end..] {
        [] => end,
        [b'\r', b'\n', ..] => end + 2,
        _ => end + 1,
    };
    (end, next)
}

pub(super) fn interpreter(path: &str) -> Option<ShellDialect> {
    match path.rsplit('/').next()? {
        "bash" | "bash.exe" => Some(Bash),
        "zsh" => Some(Zsh),
        "ksh" | "ksh93" | "mksh" => Some(Ksh),
        "sh" | "dash" | "ash" => Some(Sh),
        _ => None,
    }
}

pub(super) fn comment(sink: &mut impl Sink<Part>, at: usize, start: usize, end: usize) {
    sink.token(Part::CommentIndent, at..start);
    sink.token(Part::Comment, start..end);
    sink.token(Part::CommentMark, start..start + 1);
}

impl<S: Sink<Part>> Scanner<'_, '_, S> {
    fn directive(&mut self, comment: &str) -> bool {
        let Some((key, value)) = comment.split_once('=') else {
            return false;
        };
        let key = key.trim();
        if key.eq_ignore_ascii_case("escape") {
            let [escape @ (b'\\' | b'`')] = value.trim().as_bytes() else {
                return false;
            };
            self.escape = *escape;
            return true;
        }
        key.eq_ignore_ascii_case("syntax") || key.eq_ignore_ascii_case("check")
    }

    // Keep original source coordinates. Comment-only and empty physical lines
    // between continuations neither start an instruction nor consume the join.
    fn logical_line(&self, mut start: usize, mut end: usize, mut next: usize) -> (usize, usize) {
        while next < self.text.len() {
            let body = self.text[start..end].trim_end_matches([' ', '\t']);
            let escapes = body.bytes().rev().take_while(|&b| b == self.escape).count();
            if escapes % 2 == 0 {
                break;
            }
            loop {
                start = next;
                (end, next) = line(self.text, start);
                let body = self.text[start..end].trim_start_matches([' ', '\t']);
                if next == self.text.len() || !(body.is_empty() || body.starts_with('#')) {
                    break;
                }
            }
        }
        (end, next)
    }

    fn keyword(&mut self, at: usize, end: usize) -> Option<(Instruction, usize)> {
        let stop = at + ascii::word_len(&self.text.as_bytes()[at..end]);
        if stop < end && !self.text.as_bytes()[stop].is_ascii_whitespace() {
            return None;
        }
        let instruction = Instruction::parse(&self.text[at..stop])?;
        let part = if instruction == Instruction::Onbuild {
            Part::Onbuild
        } else {
            Part::Instruction
        };
        self.sink.token(part, at..stop);
        Some((instruction, self.skip(stop, end)))
    }

    fn instruction(&mut self, header: Range<usize>, next: usize) -> usize {
        use Instruction::*;
        let end = header.end;
        let Some((mut op, mut at)) = self.keyword(header.start, end) else {
            return next;
        };
        let deferred = op == Onbuild;
        if deferred {
            let Some(child) = self.keyword(at, end) else {
                return next;
            };
            (op, at) = child;
        }
        if matches!(op, From | Copy | Run | Healthcheck) {
            while self.text[at..end].starts_with("--") {
                let stop = self.word(at, end, Mode::Docker);
                at = self.skip(stop, end);
            }
        }
        if op == Healthcheck {
            let stop = at + ascii::word_len(&self.text.as_bytes()[at..end]);
            if !self.text[at..stop].eq_ignore_ascii_case("cmd")
                || stop < end && !self.text.as_bytes()[stop].is_ascii_whitespace()
            {
                return next;
            }
            self.sink.token(Part::Instruction, at..stop);
            at = self.skip(stop, end);
            op = Command;
        }
        if matches!(op, Run | Command | Copy | Volume | Shell)
            && let Some(program) = self.exec_form(at, end)
        {
            // COPY/ADD sources, destinations and VOLUME paths are expanded by
            // the builder even in array form (BuildKit instructions/commands.go).
            let mode = if matches!(op, Copy | Volume) {
                Mode::Paths
            } else {
                Mode::Exec
            };
            self.arguments(at..end, mode);
            if op == Shell && !deferred && !program.is_empty() {
                self.shell = interpreter(program);
            }
            return next;
        }
        match op {
            From => self.from(at, end, deferred),
            Run | Copy => return self.with_documents(at..end, next, op == Run),
            Command => self.command(at..end),
            User => self.arguments(at..end, Mode::User),
            _ => self.arguments(at..end, Mode::Docker),
        }
        next
    }

    fn from(&mut self, at: usize, end: usize, deferred: bool) {
        let image_end = self.word(at, end, Mode::Image);
        if !deferred {
            if let Some(name) = self.stage.take() {
                self.stages.insert(name, self.shell);
            }
            let image = &self.text[at..image_end];
            self.shell = if self.stages.is_empty() {
                Some(Sh)
            } else {
                self.stages
                    .get(&image.to_ascii_lowercase())
                    .copied()
                    .unwrap_or(Some(Sh))
            };
        }
        let at = self.skip(image_end, end);
        let stop = at + ascii::word_len(&self.text.as_bytes()[at..end]);
        if self.text[at..stop].eq_ignore_ascii_case("as")
            && (stop == end || self.text.as_bytes()[stop].is_ascii_whitespace())
        {
            self.sink.token(Part::Instruction, at..stop);
            let alias = self.skip(stop, end);
            let stop = self.word(alias, end, Mode::Docker);
            if !deferred && stop > alias {
                self.stage = Some(self.text[alias..stop].to_ascii_lowercase());
            }
        }
    }

    /// Join physical lines before calling the shell so a Dockerfile comment
    /// in a continued quotation cannot change the shell's quoting state.
    pub(super) fn command(&mut self, range: Range<usize>) {
        if range.is_empty() {
            return;
        }
        let Some(language) = self.shell else {
            self.arguments(range, Mode::Opaque);
            return;
        };
        let text = &self.text[..range.end];
        let mut edits = Vec::new();
        let mut at = range.start;
        while at < range.end {
            let (end, next) = line(text, at);
            let body = text[at..end].trim_end_matches([' ', '\t']);
            if at != range.start && body.trim_start_matches([' ', '\t']).starts_with('#') {
                edits.push(shell::Edit::Remove(at..next));
            } else if end != next && body.is_empty() {
                edits.push(shell::Edit::Strip(at..next));
            } else if end != next && body.ends_with(self.escape as char) {
                edits.push(shell::Edit::Strip(at + body.len() - 1..next));
            }
            at = next;
        }
        self.sink.token(Part::Program, range.clone());
        shell::script_with(
            language,
            text,
            range,
            self.sink,
            Part::Script,
            &edits,
            |r, sink| {
                let start = r.start + ascii::skip_spaces(&text.as_bytes()[r.clone()]);
                let end = r.start + text[r.clone()].trim_end_matches(['\r', '\n']).len();
                comment(sink, r.start, start, end);
            },
        );
    }
}
