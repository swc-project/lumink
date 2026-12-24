//! Project Markdown source structure into Zed's Markdown capture vocabulary.

use std::collections::VecDeque;

use crate::Input;
use crate::parser::{
    Event, EventKind, ReferenceKind, SourceLine, Span, SyntaxKind, SyntaxPart, SyntaxRole,
    span_text,
};
use lumink_core::{Capture, CaptureId};

pub(crate) const CAPTURE_NAMES: &[&str] = &[
    "text",
    "title.markup",
    "punctuation.list_marker.markup",
    "punctuation.markup",
    "punctuation.embedded.markup",
    "link_text.markup",
    "link_uri.markup",
    "emphasis.markup",
    "emphasis.strong.markup",
    "text.literal.markup",
    "strikethrough.markup",
];

const TEXT: CaptureId = CaptureId(0);
const TITLE: CaptureId = CaptureId(1);
const LIST_MARKER: CaptureId = CaptureId(2);
const PUNCTUATION: CaptureId = CaptureId(3);
const EMBEDDED: CaptureId = CaptureId(4);
const LINK_TEXT: CaptureId = CaptureId(5);
const LINK_URI: CaptureId = CaptureId(6);
const EMPHASIS: CaptureId = CaptureId(7);
const STRONG: CaptureId = CaptureId(8);
const LITERAL: CaptureId = CaptureId(9);
const STRIKETHROUGH: CaptureId = CaptureId(10);

pub(super) fn project(input: Input<'_, '_>) -> Vec<Capture> {
    let mut projection = Projection {
        source: input.source,
        ..Projection::default()
    };
    let mut fields = Vec::new();
    input.zed(|event| projection.event(event, &mut fields));
    projection.finish()
}

#[derive(Default)]
struct Projection<'a> {
    source: &'a str,
    captures: Vec<Capture>,
    prefixes: VecDeque<Span>,
    targets: Vec<LinkTarget>,
    row_cursor: u32,
    table_separator: Option<Span>,
    previous_container: Option<ContainerEnd>,
    block_end: usize,
}

enum ContainerEnd {
    List,
    Quote { next_row: u32 },
}

impl Projection<'_> {
    fn event(&mut self, event: Event<'_>, fields: &mut Vec<SyntaxPart>) {
        use EventKind::{End, Start, Token};

        let span = event.span;
        let previous = self.previous_container.take();
        match event.kind {
            Start(SyntaxKind::Paragraph) => self.block(span, TEXT),
            Start(SyntaxKind::Table) => {
                self.block(span, TEXT);
                self.table_separator = event
                    .parts(fields)
                    .iter()
                    .find(|p| p.role == SyntaxRole::Separator)
                    .map(|p| p.span);
            }
            Start(SyntaxKind::Row { .. }) => self.row_cursor = span.start,
            Start(SyntaxKind::Cell) => {
                // Only the gaps between cells can contain unescaped pipes.
                self.table_markers(Span::from(self.row_cursor..span.start));
                self.row_cursor = span.end;
            }
            End(SyntaxKind::Row { header }) => {
                self.table_markers(Span::from(self.row_cursor..span.end));
                if header && let Some(separator) = self.table_separator.take() {
                    self.table_markers(separator);
                }
            }
            Start(SyntaxKind::Heading { setext, .. }) => {
                self.block(span, TITLE);
                if setext
                    && let Some(marker) = event
                        .parts(fields)
                        .iter()
                        .find(|part| part.role == SyntaxRole::Marker)
                {
                    let paragraph = Span::from(span.start..marker.span.start);
                    self.emit(paragraph, TEXT);
                    self.emit(paragraph, TITLE);
                }
            }
            Token(SyntaxKind::ThematicBreak) => self.block(span, TITLE),
            // Block and inline math share an event kind. Only a standalone
            // display needs its own text capture.
            Token(SyntaxKind::Math { display: true })
                if self.captures[..self.block_end]
                    .last()
                    .is_none_or(|block| block.range.end <= span.start) =>
            {
                self.block(span, TEXT);
            }
            Token(SyntaxKind::Code { fenced: false }) => {
                let end = trailing_blank_lines(self.source, span.end);
                self.block(Span::from(span.start..end), TEXT);
                self.continuations(event.lines().iter().skip(1).copied());
            }
            Start(SyntaxKind::Quote | SyntaxKind::Alert | SyntaxKind::ListItem) => {
                self.container(event, event.parts(fields), previous);
            }
            Start(SyntaxKind::List { .. }) => self.previous_container = previous,
            End(SyntaxKind::ListItem | SyntaxKind::List { .. }) => {
                self.previous_container = Some(ContainerEnd::List);
            }
            End(SyntaxKind::Quote | SyntaxKind::Alert) => {
                self.previous_container = Some(ContainerEnd::Quote {
                    next_row: self.after_line_ending(span.end),
                });
            }
            Start(SyntaxKind::LinkDefinition) => {
                self.block(span, LINK_TEXT);
                if let Some(uri) = destination(self.source, event.parts(fields)) {
                    self.emit(uri, LINK_URI);
                }
            }
            Start(SyntaxKind::Link { image, reference }) => {
                self.emit(span, LINK_TEXT);
                let parts = event.parts(fields);
                let target = if let Some(label) = parts.iter().find(|p| p.role == SyntaxRole::Label)
                {
                    if !image {
                        self.emit(label.span, LINK_TEXT);
                    }
                    LinkTarget::new(self.source, parts, label.span, reference)
                } else {
                    LinkTarget::None
                };
                self.targets.push(target);
            }
            End(SyntaxKind::Link { .. }) => self.end_link(),
            Token(SyntaxKind::Autolink) if span_text(self.source, span).starts_with('<') => {
                self.emit(span, LINK_URI);
            }
            Token(SyntaxKind::Code { fenced: true }) => self.fence(event, event.parts(fields)),
            Token(SyntaxKind::FootnoteReference) => {
                self.emit(span, LINK_TEXT);
                self.emit(Span::from(span.start + 1..span.end - 1), LINK_TEXT);
            }
            Start(SyntaxKind::Emphasis) => self.emit(span, EMPHASIS),
            Start(SyntaxKind::Strong) => self.emit(span, STRONG),
            Start(SyntaxKind::Delete) => self.emit(span, STRIKETHROUGH),
            Token(SyntaxKind::CodeSpan) => self.emit(span, LITERAL),
            _ => {}
        }
    }

    fn container(
        &mut self,
        event: Event<'_>,
        parts: &[SyntaxPart],
        previous: Option<ContainerEnd>,
    ) {
        let mut lines = event.container_lines();
        let first = lines.as_mut().and_then(Iterator::next);
        if let Some(marker) = parts.iter().find(|part| part.role == SyntaxRole::Marker) {
            let mut end = marker.span.end;
            if event.kind == EventKind::Start(SyntaxKind::ListItem) {
                while self
                    .source
                    .as_bytes()
                    .get(end as usize)
                    .is_some_and(is_space)
                {
                    end += 1;
                }
                let row = first.unwrap_or_else(|| event.surface_lines()[0]).raw.start;
                let start = self.marker_start(row, event.span.start, marker.span.start, previous);
                self.emit(Span::from(start..end), LIST_MARKER);
            } else {
                if self
                    .source
                    .as_bytes()
                    .get(end as usize)
                    .is_some_and(is_space)
                {
                    end += 1;
                }
                self.emit(Span::from(event.span.start..end), PUNCTUATION);
            }
        }
        if let Some(lines) = lines {
            self.continuations(lines);
        }
    }

    fn marker_start(
        &mut self,
        row: u32,
        start: u32,
        marker: u32,
        previous: Option<ContainerEnd>,
    ) -> u32 {
        // The opening marker owns its indentation. On the row that closes
        // a container, the same spaces belong to its continuation instead.
        let continues = match previous {
            Some(ContainerEnd::List) => true,
            Some(ContainerEnd::Quote { next_row }) => row == next_row,
            None => false,
        };
        if self.prefixes.is_empty() {
            return if continues { marker } else { start };
        }
        self.flush_prefixes(row, None);
        let prefix = self.prefixes.front_mut().filter(|p| p.start == row);
        if !continues {
            return prefix.map_or(start, |p| start.max(p.end));
        }
        let Some(prefix) = prefix.filter(|p| p.end < marker) else {
            return marker;
        };
        if let Some(block) = self.captures[..self.block_end].last_mut()
            && block.range.end == prefix.end
        {
            block.range.end = marker;
        }
        prefix.end = marker;
        marker
    }

    fn end_link(&mut self) {
        // Nested images and formatting in the label precede the target.
        match self.targets.pop().unwrap() {
            LinkTarget::Reference(target) => self.emit(target, LINK_TEXT),
            LinkTarget::Inline { open, uri, close } => {
                self.emit(open, LINK_URI);
                if let Some(uri) = uri {
                    self.emit(uri, LINK_URI);
                }
                self.emit(close, LINK_URI);
            }
            LinkTarget::None => {}
        }
    }

    fn table_markers(&mut self, span: Span) {
        for (offset, byte) in span_text(self.source, span).bytes().enumerate() {
            if matches!(byte, b'|' | b'-') {
                let start = span.start + offset as u32;
                self.emit(Span::from(start..start + 1), PUNCTUATION);
            }
        }
    }

    fn after_line_ending(&self, end: u32) -> u32 {
        end + match &self.source.as_bytes()[end as usize..] {
            [b'\r', b'\n', ..] => 2,
            [b'\r' | b'\n', ..] => 1,
            _ => 0,
        }
    }

    fn block(&mut self, span: Span, kind: CaptureId) {
        // Zed includes the final line ending and the next container prefix.
        let end = self.after_line_ending(span.end);
        let range = Span::from(span.start..self.prefix_end(end));
        if !range.is_empty() {
            self.emit(range, kind);
            self.block_end = self.captures.len();
        }
    }

    fn fence(&mut self, event: Event<'_>, parts: &[SyntaxPart]) {
        let mut markers = parts.iter().filter(|part| part.role == SyntaxRole::Marker);
        if let Some(opening) = markers.next() {
            self.emit(Span::from(event.span.start..opening.span.end), EMBEDDED);
        }
        if let Some(info) = parts.iter().find(|part| part.role == SyntaxRole::Info) {
            self.emit(info.span, EMBEDDED);
        }
        if let Some(closing) = markers.next()
            && let Some(last) = event.surface_lines().last()
        {
            let start = self.prefix_end(last.raw.start);
            self.emit(
                Span::from(start.min(closing.span.start)..closing.span.end),
                EMBEDDED,
            );
        }
    }

    // Each open container describes the same consecutive physical rows as its
    // parent. Keep one slot per future row, widening prefixes as we descend.
    fn continuations(&mut self, lines: impl Iterator<Item = SourceLine>) {
        let mut index = 0;
        for line in lines {
            let start = line.raw.start;
            let end = if line.lazy { start } else { line.content.start };
            while self.prefixes.get(index).is_some_and(|s| s.start < start) {
                index += 1;
            }
            if let Some(prefix) = self.prefixes.get_mut(index) {
                debug_assert_eq!(prefix.start, start);
                prefix.end = prefix.end.max(end);
            } else {
                self.prefixes.push_back(Span { start, end });
            }
            index += 1;
        }
    }

    // Only leaf blocks look ahead. Subsequent captures drain the scanned rows.
    fn prefix_end(&self, start: u32) -> u32 {
        self.prefixes
            .iter()
            .find(|s| s.start >= start)
            .filter(|s| s.start == start)
            .map_or(start, |s| s.end)
    }

    fn emit(&mut self, range: Span, kind: CaptureId) {
        if range.is_empty() {
            return;
        }
        if !self.prefixes.is_empty() {
            self.flush_prefixes(range.start, Some(range.end));
        }
        self.captures.push(Capture { range, kind });
    }

    // Keep the current row pending until its marker has claimed indentation.
    // For a finished range, only a wider prefix precedes it at a shared start.
    #[inline(never)]
    fn flush_prefixes(&mut self, start: u32, end: Option<u32>) {
        while let Some(&p) = self.prefixes.front()
            && (p.start < start || p.start == start && end.is_some_and(|end| p.end > end))
        {
            self.prefixes.pop_front();
            if !p.is_empty() {
                self.captures.push(Capture {
                    range: p,
                    kind: PUNCTUATION,
                });
            }
        }
    }

    fn finish(mut self) -> Vec<Capture> {
        for range in self.prefixes {
            if !range.is_empty() {
                self.captures.push(Capture {
                    range,
                    kind: PUNCTUATION,
                });
            }
        }
        self.captures
    }
}

enum LinkTarget {
    None,
    Inline {
        open: Span,
        uri: Option<Span>,
        close: Span,
    },
    Reference(Span),
}

impl LinkTarget {
    fn new(
        source: &str,
        parts: &[SyntaxPart],
        label: Span,
        reference: Option<ReferenceKind>,
    ) -> Self {
        // The closing bracket of the label itself starts at label.end.
        let mut markers = parts
            .iter()
            .filter(|p| p.role == SyntaxRole::Marker && p.span.start > label.end);
        let (Some(open), Some(close)) = (markers.next(), markers.next_back()) else {
            return Self::None;
        };
        match reference {
            Some(ReferenceKind::Full) => {
                Self::Reference(Span::from(open.span.start..close.span.end))
            }
            None => Self::Inline {
                open: open.span,
                uri: destination(source, parts),
                close: close.span,
            },
            _ => Self::None,
        }
    }
}

fn destination(source: &str, parts: &[SyntaxPart]) -> Option<Span> {
    let mut fields = parts.iter().filter(|part| {
        part.role == SyntaxRole::Destination
            || part.role == SyntaxRole::Marker && matches!(span_text(source, part.span), "<" | ">")
    });
    let first = fields.next()?;
    let last = fields.next_back().unwrap_or(first);
    Some(Span::from(first.span.start..last.span.end))
}

fn trailing_blank_lines(source: &str, end: u32) -> u32 {
    let mut end = end as usize;
    let bytes = source.as_bytes();
    while end < bytes.len() {
        let mut cursor = end;
        while bytes.get(cursor).is_some_and(is_space) {
            cursor += 1;
        }
        match bytes.get(cursor) {
            Some(b'\r') if bytes.get(cursor + 1) == Some(&b'\n') => end = cursor + 2,
            Some(b'\r' | b'\n') => end = cursor + 1,
            None => return cursor as u32,
            _ => break,
        }
    }
    end as u32
}

fn is_space(byte: &u8) -> bool {
    matches!(byte, b' ' | b'\t')
}
