//! Here-documents belong to the Dockerfile reader, including the ones in a
//! deferred ONBUILD instruction. Keep their markers in lexical order.

use std::ops::Range;

use memchr::{memchr2, memmem};

use super::{
    Part,
    arguments::{Mode, continuation, gap},
    scan::{Scanner, interpreter, line},
};
use crate::{
    ascii,
    projection::Sink,
    shell::{self, ShellDialect},
};

struct Document<'a> {
    marker: Range<usize>,
    name: &'a str,
    strip: bool,
    quoted: bool,
}

fn marker(text: &str, start: usize, end: usize) -> Option<Document<'_>> {
    let word = &text[start..end];
    let prefix = word.bytes().take_while(u8::is_ascii_digit).count();
    let raw = word[prefix..].strip_prefix("<<")?;
    let strip = raw.starts_with('-');
    let raw = &raw[usize::from(strip)..];
    let (name, quoted) = match raw.as_bytes().first()? {
        b'\'' | b'"' => (raw[1..].strip_suffix(raw.as_bytes()[0] as char)?, true),
        b'\\' => (&raw[1..], true),
        _ => (raw, false),
    };
    if name.is_empty()
        || name.contains('<')
        || (!quoted && name.contains(['(', ')', ';', '|', '&', '>']))
    {
        return None;
    }
    Some(Document {
        marker: start..end,
        name,
        strip,
        quoted,
    })
}

// Only standalone words can introduce a document. In particular, quoted
// '<<EOF', shifts in $((...)) and an unquoted here-string are not openers.
fn documents(text: &str, range: Range<usize>, escape: u8) -> Vec<Document<'_>> {
    let mut docs = Vec::new();
    let b = &text.as_bytes()[..range.end];
    if memmem::find(&b[range.clone()], b"<<").is_none() {
        return docs;
    }
    let mut at = range.start;
    while at < b.len() {
        at = gap(b, at, escape, |_, _, _| {});
        let start = at;
        let mut quote = None;
        while let Some(&ch) = b.get(at) {
            if quote.is_none()
                && (ch.is_ascii_whitespace() || continuation(b, at, escape).is_some())
            {
                break;
            }
            if ch == escape && quote != Some(b'\'') {
                at = (at + 2).min(b.len());
                continue;
            }
            if Some(ch) == quote {
                quote = None;
            } else if quote.is_none() && matches!(ch, b'\'' | b'"') {
                quote = Some(ch);
            }
            at += 1;
        }
        if let Some(doc) = marker(text, start, at) {
            docs.push(doc);
        }
    }
    docs
}

fn script_language(body: &str, default: Option<ShellDialect>) -> Option<ShellDialect> {
    let Some(first) = body.strip_prefix("#!") else {
        return default;
    };
    let mut words = first[..ascii::line_end(first.as_bytes())].split_ascii_whitespace();
    let command = words.next()?;
    if command.ends_with("/env") {
        interpreter(words.find(|word| !word.starts_with('-'))?)
    } else {
        interpreter(command)
    }
}

impl<S: Sink<Part>> Scanner<'_, '_, S> {
    pub(super) fn with_documents(
        &mut self,
        header: Range<usize>,
        mut next: usize,
        run: bool,
    ) -> usize {
        let docs = documents(self.text, header.clone(), self.escape);
        let mut at = header.start;
        for doc in &docs {
            self.header_piece(at..doc.marker.start, run);
            self.sink.token(Part::Marker, doc.marker.clone());
            at = doc.marker.end;
        }
        self.header_piece(at..header.end, run);

        // A standalone RUN <<EOF executes the document itself. Other redirects
        // feed data to the command, and COPY/ADD always describe file contents.
        let program = if let [doc] = docs.as_slice()
            && run
            && doc.marker.start == header.start
        {
            let command = self.text[doc.marker.end..header.end]
                .split_ascii_whitespace()
                .next();
            Some(command.map_or(self.shell, interpreter))
        } else {
            None
        };
        for doc in docs {
            let start = next;
            while next < self.text.len() {
                let (end, after) = line(self.text, next);
                let raw = &self.text[next..end];
                let body = if doc.strip {
                    raw.trim_start_matches('\t')
                } else {
                    raw
                };
                if body == doc.name {
                    break;
                }
                if program.is_none() {
                    self.content(next..end, &doc);
                }
                next = after;
            }
            if let Some(default) = program {
                let body = &self.text[start..next];
                let script = if doc.strip {
                    body.trim_start_matches('\t')
                } else {
                    body
                };
                if let Some(language) = script_language(script, default) {
                    self.script_body(start..next, language, doc.strip);
                } else {
                    self.sink.token(
                        Part::Content {
                            quoted: doc.quoted,
                            strip: doc.strip,
                        },
                        start..next,
                    );
                }
            }
            if next == self.text.len() {
                break;
            }
            let (end, after) = line(self.text, next);
            self.sink.token(Part::Marker, end - doc.name.len()..end);
            next = after;
        }
        next
    }

    fn script_body(&mut self, range: Range<usize>, language: ShellDialect, strip: bool) {
        self.sink.token(Part::Program, range.clone());
        if !strip {
            shell::script(language, self.text, range, self.sink, Part::Script);
            return;
        }
        let mut edits = Vec::new();
        let mut at = range.start;
        while at < range.end {
            let (end, next) = line(self.text, at);
            let start = end - self.text[at..end].trim_start_matches('\t').len();
            if start > at {
                edits.push(shell::Edit::Strip(at..start));
            }
            at = next;
        }
        shell::script_with(
            language,
            self.text,
            range,
            self.sink,
            Part::Script,
            &edits,
            |_, _| {},
        );
    }

    fn header_piece(&mut self, range: Range<usize>, run: bool) {
        if run {
            self.command(range);
        } else {
            self.arguments(range, Mode::Docker);
        }
    }

    fn content(&mut self, range: Range<usize>, doc: &Document<'_>) {
        self.sink.token(
            Part::Content {
                quoted: doc.quoted,
                strip: doc.strip,
            },
            range.clone(),
        );
        if doc.quoted {
            return;
        }
        let mut at = range.start;
        let b = self.text.as_bytes();
        while let Some(i) = memchr2(b'$', b'\\', &b[at..range.end]) {
            at += i;
            if b[at] == b'\\' {
                at = (at + 2).min(range.end);
            } else {
                at = self.expansion(at, range.end, None);
            }
        }
    }
}
