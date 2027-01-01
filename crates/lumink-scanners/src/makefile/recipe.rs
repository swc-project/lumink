//! Commands pass through Make before the shell sees them. Mask references
//! as single words and collapse $$ to a literal dollar. A single shell scan
//! then retains quote, command and argument scopes across these edits.

use memchr::memchr3;

use super::{Part, Scanner, Sink, ascii, expand::reference_end, scan::logical_line, shell};

fn flags(text: &str, start: usize) -> usize {
    start
        + text.as_bytes()[start..]
            .iter()
            .take_while(|&&b| matches!(b, b'+' | b'-' | b'@'))
            .count()
}

impl<'s, S: Sink<Part<'s>>> Scanner<'s, '_, S> {
    pub(super) fn recipe(
        &mut self,
        start: usize,
        body: usize,
        mut end: usize,
        mut next: usize,
    ) -> usize {
        if self.one_shell {
            while self.source[next..].starts_with(self.prefix) {
                (end, next) = logical_line(self.source.as_bytes(), next);
            }
        }
        self.sink.token(Part::Recipe, start..end);
        let at = body + ascii::skip_spaces(&self.source.as_bytes()[body..end]);
        let command = flags(&self.source[..end], at);
        if command != at {
            self.sink
                .token(Part::Flags(&self.source[at..command]), at..command);
            for i in at..command {
                self.sink.token(Part::Flag, i..i + 1);
            }
        }
        self.script(command, end, 0, true);
        next
    }

    pub(super) fn command(&mut self, start: usize, end: usize, depth: usize) {
        self.script(start, end, depth, false);
    }

    fn script(&mut self, start: usize, end: usize, depth: usize, recipe: bool) {
        if start == end {
            return;
        }
        let source = self.source;
        let text = &source[..end];
        let b = text.as_bytes();
        let mut edits = Vec::new();
        let mut at = start;
        while let Some(off) = memchr3(b'$', b'\n', b'\r', &b[at..]) {
            at += off;
            if b[at] == b'$' {
                let next = reference_end(text, at);
                if text[at..].starts_with("$$") {
                    edits.push(shell::Edit::Dollar(at));
                } else {
                    edits.push(shell::Edit::Hole(at..next));
                }
                at = next;
            } else {
                let continuation = at != start && b[at - 1] == b'\\';
                at += if text[at..].starts_with("\r\n") { 2 } else { 1 };
                if recipe && text[at..].starts_with(self.prefix) {
                    let line = at;
                    at += self.prefix.len_utf8();
                    if self.one_shell && !continuation {
                        at = flags(text, at);
                    }
                    edits.push(shell::Edit::Strip(line..at));
                }
            }
        }

        self.sink.token(Part::Shell, start..end);
        let dialect = self.shell;
        if edits.is_empty() {
            return shell::script(dialect, source, start..end, self.sink, Part::Script);
        }
        let shell_depth = self.shell_depth + 1;
        shell::script_with(
            dialect,
            source,
            start..end,
            self.sink,
            Part::Script,
            &edits,
            |range, sink| {
                let mut inner = Scanner::new(source, sink);
                inner.shell = dialect;
                inner.shell_depth = shell_depth;
                inner.reference(range.start, range.end, depth + 1);
            },
        );
    }
}
