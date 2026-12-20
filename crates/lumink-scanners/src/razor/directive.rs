//! Razor keywords can introduce a single line, a markup section, a C#
//! block or a control statement. In particular, `@using` has two forms.

use super::{Block, Part, Scanner, Sink};
use crate::{ascii, code};

impl<'src, S: Sink<Part<'src>>> Scanner<'src, '_, S> {
    pub(super) fn directive(
        &mut self,
        start: usize,
        end: usize,
        name: &'src str,
        depth: usize,
    ) -> Option<usize> {
        if let Some((word, keyword)) = self.statement_head(start + 1, name) {
            return Some(self.statement(start, word, keyword, depth));
        }
        let next = self.bytes.get(end);
        let separate = next.is_none_or(u8::is_ascii_whitespace);
        match name {
            "code" | "functions" if separate || next == Some(&b'{') => {
                self.keyword(start, end, name);
                Some(self.block_after(end, Block::Directive, depth))
            }
            "section" if separate => {
                self.sink.open(Part::Section, start);
                self.keyword(start, end, name);
                let at = self.spaces(end);
                let after = code::ident_end(self.source, at, b"");
                self.sink.token(Part::SectionName, at..after);
                let end = self.block_after(after, Block::Section, depth);
                self.sink.close(end);
                Some(end)
            }
            "page" | "inject" | "model" | "inherits" | "implements" | "using" | "layout"
            | "attribute" | "namespace" | "typeparam" | "preservewhitespace" | "rendermode"
            | "addTagHelper" | "removeTagHelper" | "tagHelperPrefix"
                if separate =>
            {
                let stop = end + ascii::line_end(&self.bytes[end..]);
                let args = end + ascii::skip_spaces(&self.bytes[end..stop]);
                self.sink.token(Part::Directive, start..stop);
                self.keyword(start, end, name);
                match name {
                    "page" | "attribute" | "preservewhitespace" => self.code(args..stop),
                    "addTagHelper" | "removeTagHelper" | "tagHelperPrefix" => {
                        self.tag_helper(args, stop);
                    }
                    _ => self.types(name, args, stop),
                }
                Some(stop)
            }
            _ => None,
        }
    }

    fn keyword(&mut self, start: usize, end: usize, name: &'src str) {
        self.sink.token(Part::DirectiveMark(name), start..start + 1);
        self.sink.token(Part::Keyword(name), start + 1..end);
    }

    fn block_after(&mut self, end: usize, kind: Block, depth: usize) -> usize {
        let open = self.spaces(end);
        if self.bytes.get(open) == Some(&b'{') {
            self.block(open, kind, depth)
        } else {
            end
        }
    }

    pub(super) fn statement_head(
        &self,
        word: usize,
        name: &'src str,
    ) -> Option<(usize, &'src str)> {
        let (word, name) = if name == "await" {
            let next = self.spaces(word + name.len());
            let target = self.word(next);
            if !matches!(target, "foreach" | "using") {
                return None;
            }
            (next, target)
        } else {
            (word, name)
        };
        match name {
            "if" | "switch" | "while" | "for" | "foreach" | "do" | "try" | "lock" => {
                Some((word, name))
            }
            "using" if self.bytes.get(self.spaces(word + name.len())) == Some(&b'(') => {
                Some((word, name))
            }
            _ => None,
        }
    }

    // Parse trailing clauses iteratively. Their leading whitespace belongs
    // to the new TextMate parent, not to the statement which just closed.
    pub(super) fn statement(
        &mut self,
        start: usize,
        word: usize,
        mut name: &'src str,
        depth: usize,
    ) -> usize {
        self.sink.open(Part::Statement(name), start);
        let mut at = word + name.len();
        if word == start + 1 {
            self.keyword(start, at, name);
        } else {
            self.sink.token(Part::ExpressionMark, start..start + 1);
            self.sink.token(Part::Coroutine, start..start + 1);
            self.await_prefix(start + 1, word);
            self.sink.token(Part::Keyword(name), word..at);
        }
        loop {
            let mut next = self.spaces(at);
            if name == "else" && self.word(next) == "if" {
                at = next + 2;
                self.sink.token(Part::Continuation("if"), next..at);
                next = self.spaces(at);
            }
            if self.bytes.get(next) == Some(&b'(') {
                at = self.condition(next, false);
            }
            let kind = if name == "switch" {
                Block::Switch
            } else {
                Block::Statement
            };
            let end = self.block_after(at, kind, depth);
            self.sink.close(end);
            if at == end {
                return end;
            }
            let word = self.spaces(end);
            let next = self.word(word);
            let follows = matches!(
                (name, next),
                ("if" | "else", "else") | ("try" | "catch", "catch" | "finally") | ("do", "while")
            );
            if !follows {
                return end;
            }
            name = next;
            at = word + name.len();
            self.sink.open(Part::Statement(name), end);
            self.sink.token(Part::Continuation(name), word..at);
            if matches!(name, "catch" | "finally") {
                self.sink.token(Part::Exception, word..at);
            }
        }
    }

    pub(super) fn word(&self, start: usize) -> &'src str {
        &self.source[start..code::ident_end(self.source, start, b"")]
    }

    // Types in Razor directives lack the surrounding C# declaration needed
    // to infer their role. Keep these paths distinct from ordinary identifiers.
    fn types(&mut self, directive: &str, mut at: usize, stop: usize) {
        let argument = &self.source[at..stop];
        let property = if directive == "inject" {
            argument
                .split_ascii_whitespace()
                .next_back()
                .map(|word| at + argument.trim_ascii_end().len() - word.len())
                .filter(|&start| start > at)
        } else {
            None
        };
        let mut namespace = matches!(directive, "using" | "namespace");
        let mut generic = 0usize;
        while at < stop {
            let part = match self.bytes[at] {
                b'.' if namespace && directive == "using" => Part::Delimiter,
                b'.' => Part::Dot,
                b';' => Part::Semicolon,
                b'=' => {
                    namespace = false;
                    Part::Assign
                }
                b'<' => {
                    generic += 1;
                    Part::TypeBegin
                }
                b'>' => {
                    generic = generic.saturating_sub(1);
                    Part::TypeEnd
                }
                b',' => Part::Comma,
                b' ' | b'\t' => {
                    at += 1;
                    continue;
                }
                _ => {
                    let end = code::ident_end(self.source, at, b"");
                    if at == end {
                        self.code(at..stop);
                        break;
                    }
                    let next = end + ascii::skip_spaces(&self.bytes[end..stop]);
                    let name = &self.source[at..end];
                    let part = if directive == "rendermode" {
                        Part::RenderMode
                    } else if property == Some(at) {
                        Part::Property
                    } else if namespace && name == "static" {
                        namespace = false;
                        Part::Static
                    } else if namespace && self.bytes.get(next) == Some(&b'=') {
                        Part::Alias
                    } else if namespace {
                        Part::Namespace
                    } else {
                        Part::TypeName
                    };
                    self.sink.token(part, at..end);
                    if matches!(part, Part::TypeName)
                        && (directive == "inject"
                            || generic > 0
                            || self.bytes.get(next) == Some(&b'<'))
                    {
                        self.sink.token(Part::Type, at..end);
                    }
                    at = end;
                    continue;
                }
            };
            self.sink.token(part, at..at + 1);
            at += 1;
        }
    }

    fn tag_helper(&mut self, mut at: usize, stop: usize) {
        self.sink.token(Part::TagHelper, at..stop);
        while at < stop {
            let part = match self.bytes[at] {
                b'*' => Part::Wildcard,
                b'.' | b',' => Part::Delimiter,
                b':' => Part::PrefixColon,
                _ => {
                    let end = code::ident_end(self.source, at, b"");
                    if end > at {
                        self.sink.token(Part::HelperName, at..end);
                        at = end;
                    } else {
                        at = ascii::next_char(self.source, at);
                    }
                    continue;
                }
            };
            self.sink.token(part, at..at + 1);
            at += 1;
        }
    }
}
