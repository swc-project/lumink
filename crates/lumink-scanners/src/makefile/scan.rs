//! Classify each logical line by unescaped separators outside expansions.
//! A target-specific assignment has both a rule colon and an assignment
//! operator. An attached recipe ends the header at its first semicolon.

use std::ops::Range;

use swc_next_simd::memchr::AsciiByteSet;

use super::expand::{Context, reference_end};
use super::{MAX_DEPTH, Makefile, Part, Scanner, ShellDialect, Sink, ascii};

pub(super) fn scan<'s>(_: Makefile, source: &'s str, sink: &mut impl Sink<Part<'s>>) {
    let mut scanner = Scanner::new(source, sink);
    let mut start = usize::from(source.starts_with('\u{feff}')) * '\u{feff}'.len_utf8();
    while start < source.len() {
        let (end, next) = logical_line(source.as_bytes(), start);
        start = if scanner.definitions == 0 && source[start..].starts_with(scanner.prefix) {
            scanner.recipe(start, start + scanner.prefix.len_utf8(), end, next)
        } else {
            scanner.line(start, end, next)
        };
    }

    // A define has both a block scope and its body. Definitions suppress
    // conditionals until all matching endef lines have been seen.
    for _ in 0..scanner.definitions.min(MAX_DEPTH) {
        scanner.sink.close(source.len());
        scanner.sink.close_scope(source.len());
    }
    for _ in 0..scanner.conditions.min(MAX_DEPTH) {
        scanner.sink.close_scope(source.len());
    }
}

pub(super) fn logical_line(bytes: &[u8], mut at: usize) -> (usize, usize) {
    loop {
        let end = at + ascii::line_end(&bytes[at..]);
        if end == bytes.len() {
            return (end, end);
        }
        let next = end
            + if bytes[end..].starts_with(b"\r\n") {
                2
            } else {
                1
            };
        let escapes = bytes[at..end]
            .iter()
            .rev()
            .take_while(|&&b| b == b'\\')
            .count();
        if escapes % 2 == 0 {
            return (end, next);
        }
        at = next;
    }
}

struct Header {
    colon: Option<Range<usize>>,
    assignment: Option<Range<usize>>,
    body: usize,
    attached: bool,
}

fn header(text: &str, mut at: usize, head: &str) -> Header {
    const SPECIAL: AsciiByteSet = AsciiByteSet::new(b"$\\#:=;&?!+");
    let b = text.as_bytes();
    // Condition arguments and include paths can contain literal colons
    // and equals signs. A directive-shaped variable name still wins when
    // an assignment operator immediately follows it.
    let directive = matches!(
        head,
        "ifeq"
            | "ifneq"
            | "ifdef"
            | "ifndef"
            | "else"
            | "include"
            | "sinclude"
            | "-include"
            | "vpath"
            | "load"
            | "-load"
    ) && !matches!(
        &b[spaces(text, at + head.len())..],
        [b'=' | b':', ..] | [b'?' | b'+' | b'!', b'=', ..]
    );
    let mut h = Header {
        colon: None,
        assignment: None,
        body: b.len(),
        attached: false,
    };
    while let Some(offset) = SPECIAL.find(&b[at..]) {
        at += offset;
        match b[at] {
            b'$' => {
                at = reference_end(text, at);
                continue;
            }
            b'\\' if matches!(b.get(at + 1), Some(b'\\' | b'#' | b':' | b'=' | b';')) => {
                at += 2;
                continue;
            }
            b'#' => {
                h.body = at;
                break;
            }
            _ if h.assignment.is_some() || directive => (),
            b';' if h.colon.is_some() => {
                h.body = at;
                h.attached = true;
                break;
            }
            _ => {
                let len = match &b[at..] {
                    [b':', b':', b':', b'=', ..] => 4,
                    [b':', b':', b'=', ..] => 3,
                    [b':' | b'?' | b'+' | b'!', b'=', ..] => 2,
                    [b'=', ..] => 1,
                    _ => 0,
                };
                if len != 0 {
                    h.assignment = Some(at..at + len);
                    at += len;
                    continue;
                }
                let len = match &b[at..] {
                    [b'&', b':', b':', ..] => 3,
                    [b'&' | b':', b':', ..] => 2,
                    [b':', ..] => 1,
                    _ => 0,
                };
                if len != 0 && h.colon.is_none() {
                    h.colon = Some(at..at + len);
                    at += len;
                    continue;
                }
            }
        }
        at += 1;
    }
    h
}

fn spaces(text: &str, start: usize) -> usize {
    start + ascii::skip_spaces(&text.as_bytes()[start..])
}

fn first(text: &str, at: usize) -> &str {
    let word = &text[at..];
    &word[..word.find(char::is_whitespace).unwrap_or(word.len())]
}

fn is_modifier(word: &str) -> bool {
    matches!(word, "override" | "export" | "private" | "unexport")
}

fn is_condition(word: &str) -> bool {
    matches!(word, "ifeq" | "ifneq" | "ifdef" | "ifndef")
}

impl<'s, 'out, S: Sink<Part<'s>>> Scanner<'s, 'out, S> {
    pub(super) fn new(source: &'s str, sink: &'out mut S) -> Self {
        Self {
            source,
            sink,
            shell: ShellDialect::Sh,
            prefix: '\t',
            one_shell: false,
            shell_depth: 0,
            definitions: 0,
            conditions: 0,
        }
    }

    fn line(&mut self, start: usize, end: usize, next: usize) -> usize {
        let text = &self.source[..end];
        let left = spaces(text, start);
        let head = first(text, left);
        if self.definitions != 0 {
            if text[start..].starts_with(self.prefix) || !matches!(head, "define" | "endef") {
                self.expand(start, end, Context::Plain, 0);
                return next;
            }
            if head == "endef" {
                self.definitions -= 1;
                if self.definitions < MAX_DEPTH {
                    self.sink.close(start);
                }
                let finish = left + head.len();
                self.sink.token(Part::Directive(head), left..finish);
                if self.definitions < MAX_DEPTH {
                    self.sink.close_scope(finish);
                }
                let comment = spaces(text, finish);
                if text[comment..].starts_with('#') {
                    self.comment(comment, end);
                }
                return next;
            }
        }
        if left == end {
            return next;
        }
        if text.as_bytes()[left] == b'#' {
            self.sink.token(Part::Indent, start..left);
            self.comment(left, end);
            return next;
        }
        let h = header(text, left, head);
        let body = &text[..h.body];
        let mut after = left;
        let mut word = &head[..head.len().min(h.body - left)];
        while h.colon.is_none() && is_modifier(word) {
            after = spaces(body, after + word.len());
            word = first(body, after);
        }
        let define = (word == "define" && h.colon.is_none())
            .then(|| spaces(body, after + word.len()))
            .filter(|&at| at < h.assignment.as_ref().map_or(h.body, |op| op.start));

        if let Some(colon) = h.colon {
            let rule_end = if h.attached { h.body } else { end };
            self.sink.token(Part::Rule, start..rule_end);
            self.words(left, colon.start, Context::Target);
            self.sink.token(Part::Colon, colon.clone());
            self.sink.token(Part::Prerequisites, colon.end..rule_end);
            if let Some(op) = h.assignment {
                let name = self.emit_modifiers(spaces(body, colon.end), op.start, true);
                self.assignment(name, op, h.body, false);
            } else {
                self.words(colon.end, h.body, Context::Prerequisites);
            }
        } else if let Some(name_start) = define {
            if self.definitions < MAX_DEPTH {
                self.sink.open_scope(Part::Conditional, start);
            }
            self.emit_modifiers(left, after, false);
            let pos = after + word.len();
            self.sink.token(Part::Directive(word), after..pos);
            let last = h.assignment.as_ref().map_or(h.body, |op| op.start);
            self.variable(name_start, last, false);
            if let Some(op) = h.assignment {
                self.sink.token(Part::Operator, op);
            }
        } else if let Some(op) = h.assignment {
            let name = if after == left {
                left
            } else {
                self.emit_modifiers(left, op.start, true)
            };
            self.assignment(name, op, h.body, true);
        } else {
            self.emit_modifiers(left, after, false);
            if left != after {
                if word == "undefine" {
                    self.directive(body, start, after, end, word);
                } else {
                    self.words(after, h.body, Context::Plain);
                }
            } else {
                self.directive(body, start, left, end, word);
            }
        }
        if h.attached {
            self.sink.token(Part::Separator, h.body..h.body + 1);
            return self.recipe(h.body + 1, h.body + 1, end, next);
        } else if h.body < end {
            self.comment(h.body, end);
        }
        if define.is_some() {
            if self.definitions < MAX_DEPTH {
                self.sink.open(Part::Text, next);
            }
            self.definitions += 1;
        }
        next
    }

    fn emit_modifiers(&mut self, mut at: usize, end: usize, assignment: bool) -> usize {
        let text = &self.source[..end];
        while at < end {
            let word = first(text, at);
            if !is_modifier(word) {
                break;
            }
            let next = spaces(text, at + word.len());
            // In "export = value" the final word is the variable itself.
            if assignment && next == end {
                break;
            }
            self.sink.token(Part::Directive(word), at..at + word.len());
            at = next;
        }
        at
    }

    fn directive(
        &mut self,
        text: &'s str,
        start: usize,
        at: usize,
        line_end: usize,
        word: &'s str,
    ) {
        let end = text.len();
        let pos = at + word.len();
        let context = match word {
            "ifeq" | "ifneq" | "ifdef" | "ifndef" => {
                if self.conditions < MAX_DEPTH {
                    self.sink.open_scope(Part::Conditional, start);
                }
                self.conditions += 1;
                self.sink.token(Part::Directive(word), at..pos);
                self.sink.token(Part::Condition, pos..line_end);
                self.expand(pos, end, Context::Condition, 0);
                return;
            }
            "else" => {
                let then = spaces(text, pos);
                let condition = first(text, then);
                let last = if is_condition(condition) {
                    then + condition.len()
                } else {
                    pos
                };
                if last > pos {
                    self.sink.token(Part::ElseIf, at..last);
                    self.sink.token(Part::ConditionWord, at..pos);
                    self.sink.token(Part::ConditionWord, then..last);
                } else {
                    self.sink.token(Part::Directive(word), at..pos);
                }
                self.expand(last, end, Context::Condition, 0);
                return;
            }
            "endif" => {
                self.sink.token(Part::Directive(word), at..pos);
                if self.conditions > 0 {
                    self.conditions -= 1;
                    if self.conditions < MAX_DEPTH {
                        self.sink.close_scope(pos);
                    }
                }
                return;
            }
            "include" | "-include" | "sinclude" | "vpath" | "load" | "-load" => Context::Pattern,
            "undefine" => Context::Plain,
            _ => {
                self.expand(at, end, Context::Plain, 0);
                return;
            }
        };
        self.sink.token(Part::Directive(word), at..pos);
        self.words(pos, end, context);
    }

    fn comment(&mut self, start: usize, end: usize) {
        self.sink.token(Part::Comment, start..end);
        if !S::SCOPES {
            return;
        }
        self.sink.token(Part::Hash, start..start + 1);
        let b = self.source.as_bytes();
        for offset in memchr::memchr2_iter(b'\r', b'\n', &b[start..end]) {
            let at = start + offset;
            if b[at - 1] == b'\\' {
                self.sink.token(Part::Continuation, at - 1..at);
            }
        }
    }

    fn assignment(&mut self, name: usize, op: Range<usize>, end: usize, global: bool) {
        let after = op.end;
        let text = &self.source[..end];
        let key = self.variable(name, op.start, true);
        self.sink.token(Part::Operator, op.clone());
        let value = spaces(text, after);
        if &text[op] == "!=" {
            self.command(value, end, 0);
            return;
        }
        if global {
            match key {
                ".RECIPEPREFIX" => {
                    self.prefix = text[value..].trim_end().chars().next().unwrap_or('\t')
                }
                "SHELL" => {
                    self.shell = match text[value..].trim_end().rsplit('/').next() {
                        Some("bash") => ShellDialect::Bash,
                        Some("zsh") => ShellDialect::Zsh,
                        _ => ShellDialect::Sh,
                    }
                }
                _ => (),
            }
        }
        self.sink.token(Part::Text, value..end);
        self.expand(value, end, Context::Plain, 0);
    }

    fn variable(&mut self, start: usize, end: usize, assignment: bool) -> &'s str {
        let name = self.source[start..end].trim_end();
        let last = start + name.len();
        if S::SCOPES {
            self.sink.token(Part::Variable, start..last);
        } else if assignment {
            self.sink.token(Part::AssignmentName, start..last);
            self.sink.token(Part::Name(name), start..last);
        }
        self.expand(start, last, Context::Plain, 0);
        name
    }

    // Expansions may contain spaces, so a simple split_whitespace would
    // give a target such as $(addprefix out/,$(FILES)) the wrong parent.
    fn words(&mut self, mut at: usize, end: usize, context: Context) {
        let text = &self.source[..end];
        let b = text.as_bytes();
        while at < end {
            if b[at].is_ascii_whitespace() {
                at += 1;
                continue;
            }
            if context == Context::Prerequisites && matches!(b[at], b'|' | b':') {
                self.sink.token(Part::Separator, at..at + 1);
                at += 1;
                continue;
            }
            if b[at] == b'\\' && matches!(b.get(at + 1), Some(b'\r' | b'\n')) {
                self.sink.token(Part::Continuation, at..at + 1);
                at += 1;
                continue;
            }
            let start = at;
            let mut pattern = false;
            let mut expansion = false;
            while at < end && !b[at].is_ascii_whitespace() {
                if context == Context::Prerequisites && matches!(b[at], b'|' | b':') {
                    break;
                }
                match b[at] {
                    b'$' => {
                        expansion = true;
                        at = reference_end(text, at);
                    }
                    b'%' | b'*' | b'?' => {
                        pattern = true;
                        at += 1;
                    }
                    b'\\' if matches!(b.get(at + 1), Some(b' ' | b'\t' | b'\\' | b'|' | b':')) => {
                        at += 2
                    }
                    _ => at += 1,
                }
            }
            let name = &text[start..at];
            if context == Context::Target {
                self.sink.token(Part::Target(name), start..at);
                self.one_shell |= name == ".ONESHELL";
            } else if context == Context::Plain {
                self.sink.token(Part::Variable, start..at);
            }
            if !S::SCOPES && !expansion && pattern {
                self.sink.token(Part::Pattern, start..at);
            }
            if expansion || S::SCOPES && (pattern || name.ends_with('\\')) {
                self.expand(start, at, context, 0);
            }
        }
    }
}
