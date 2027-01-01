//! Literal regions must skip the HTML host as well as template expressions.
//! Nunjucks counts nested blocks. Django matches the label on endverbatim.

use super::*;
use memchr::memchr2;

struct Fence<'s> {
    start: usize,
    name_at: usize,
    name: &'s str,
    label: &'s str,
    closer: usize,
}

impl<'s, S: Sink<Part<'s>>> Scanner<'s, '_, S> {
    pub(super) fn raw(&mut self, name_at: usize, name: &'s str) -> bool {
        if !matches!(
            (self.lang, name),
            (Jinja | Nunjucks, "raw")
                | (Twig | Nunjucks | Django, "verbatim")
                | (Django, "comment")
        ) {
            return false;
        }
        let Some(first) = self.fence(self.at, name_at, name) else {
            return false;
        };
        let last = self.matching_fence(&first);
        if self.lang == Django && name == "comment" {
            let end = last.map_or(self.source.len(), |f| f.closer + 2);
            self.emit(Part::BlockComment, end);
            return true;
        }

        let outer = matches!(self.lang, Jinja | Twig);
        if outer {
            self.sink.open(Part::Section(Section::Raw), self.at);
        }
        self.emit_fence(first, outer);
        self.emit(
            Part::RawText,
            last.as_ref().map_or(self.source.len(), |f| f.start),
        );
        if let Some(fence) = last {
            self.emit_fence(fence, outer);
        }
        if outer {
            self.sink.close(self.at);
        }
        true
    }

    fn fence(&self, start: usize, name_at: usize, name: &'s str) -> Option<Fence<'s>> {
        let content = self.spaces(name_at + name.len());
        let (label, closer) = if self.lang == Django {
            // Stop at another opener even for a malformed header. A run of
            // unterminated candidates cannot repeatedly search the same tail.
            let mut end = content;
            loop {
                end += memchr2(b'{', b'%', &self.bytes()[end..])?;
                if self.bytes()[end..].starts_with(b"%}") {
                    break;
                }
                if self.bytes()[end..].starts_with(b"{%") {
                    return None;
                }
                end += 1;
            }
            (self.source[content..end].trim_end(), end)
        } else {
            let trim = self.trim(content, Section::Statement, false);
            if !self.bytes()[content + usize::from(trim)..].starts_with(b"%}") {
                return None;
            }
            ("", content)
        };
        Some(Fence {
            start,
            name_at,
            name,
            label,
            closer,
        })
    }

    fn matching_fence(&self, first: &Fence<'s>) -> Option<Fence<'s>> {
        // Split a named Django label once. Repeated mismatched closers must
        // not keep rescanning a potentially long opening label.
        let label: Vec<_> = if first.name == "verbatim" {
            first.label.split_whitespace().collect()
        } else {
            Vec::new()
        };
        let mut depth = 1usize;
        let mut at = first.closer + 2;
        while let Some(next) = memmem::find(&self.bytes()[at..], b"{%") {
            let start = at + next;
            at = start + 2;
            let name_at = self.spaces(at + usize::from(self.trim(at, Section::Statement, true)));
            let name = &self.source[name_at..code::ident_end(self.source, name_at, b"")];
            if name.strip_prefix("end") == Some(first.name) {
                if let Some(last) = self.fence(start, name_at, name) {
                    if !label.iter().copied().eq(last.label.split_whitespace()) {
                        continue;
                    }
                    depth -= 1;
                    if depth == 0 {
                        return Some(last);
                    }
                }
            } else if self.lang == Nunjucks
                && name == first.name
                && self.fence(start, name_at, name).is_some()
            {
                depth += 1;
            }
        }
        None
    }

    fn emit_fence(&mut self, fence: Fence<'s>, outer: bool) {
        if !outer {
            self.sink.open(Part::Section(Section::Statement), self.at);
        }
        self.marker(Section::Raw, true);
        self.at = fence.name_at;
        self.emit(Part::Tag(fence.name), self.at + fence.name.len());
        if !fence.label.is_empty() {
            self.at = self.spaces(self.at);
            self.emit(Part::Label, self.at + fence.label.len());
        }
        self.at = fence.closer;
        self.marker(Section::Raw, false);
        if !outer {
            self.sink.close(self.at);
        }
    }
}
