//! Project Markdown source structure into Zed's Markdown capture vocabulary.

use lumink_core::{Capture, CaptureId};
use markdown_tree::{
    ReferenceKind, SourceLine, Span, SyntaxCursor, SyntaxKind, SyntaxPart, SyntaxRole, SyntaxView,
};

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

pub(crate) fn project(source: &str, root: &SyntaxCursor<'_>) -> Vec<Capture> {
    let mut captures = Captures::default();
    let mut fields = Vec::new();
    root.for_each_child(|block| {
        project_node(source, &block, &mut fields, &mut captures);
        captures.finish_block();
    });
    captures.output
}

#[derive(Default)]
struct Captures {
    output: Vec<Capture>,
    prefixes: Vec<Span>,
    next: usize,
}

impl Captures {
    // Each container covers consecutive physical lines. The outer container
    // supplies one slot per continuation line, including empty slots for lazy
    // continuations. Nested containers only extend the corresponding prefix.
    fn container(&mut self, lines: impl Iterator<Item = SourceLine>) {
        let mut i = self.next;
        for line in lines.skip(1) {
            let start = line.raw.start;
            while self.prefixes.get(i).is_some_and(|p| p.start < start) {
                i += 1;
            }
            if i == self.prefixes.len() {
                self.prefixes.push(Span::new(start, start));
            }
            let prefix = &mut self.prefixes[i];
            debug_assert_eq!(prefix.start, start);
            if !line.lazy {
                prefix.end = prefix.end.max(line.content.start);
            }
            i += 1;
        }
    }

    // Blocks are visited in source order. Only look ahead through this block.
    fn prefix_end(&self, offset: usize) -> usize {
        for prefix in &self.prefixes[self.next..] {
            if prefix.start == offset {
                return prefix.end;
            }
            if prefix.start > offset {
                break;
            }
        }
        offset
    }

    fn block(&mut self, source: &str, span: Span, kind: CaptureId) {
        // Zed includes the final line ending and the next container prefix.
        let end = span.end
            + match &source.as_bytes()[span.end..] {
                [b'\r', b'\n', ..] => 2,
                [b'\r' | b'\n', ..] => 1,
                _ => 0,
            };
        self.emit(Span::new(span.start, self.prefix_end(end)), kind);
    }

    fn finish_block(&mut self) {
        for i in self.next..self.prefixes.len() {
            self.push(self.prefixes[i], PUNCTUATION);
        }
        self.prefixes.clear();
        self.next = 0;
    }

    fn emit(&mut self, span: Span, kind: CaptureId) {
        if span.start >= span.end {
            return;
        }
        while let Some(&prefix) = self.prefixes.get(self.next)
            && (prefix.start < span.start || prefix.start == span.start && prefix.end > span.end)
        {
            self.next += 1;
            self.push(prefix, PUNCTUATION);
        }
        self.push(span, kind);
    }

    fn push(&mut self, span: Span, kind: CaptureId) {
        if span.start >= span.end {
            return;
        }
        self.output.push(Capture {
            // Lumink checks that the source fits u32 before collection.
            range: (span.start as u32..span.end as u32).into(),
            kind,
        });
    }
}

fn project_node(
    source: &str,
    node: &SyntaxCursor<'_>,
    fields: &mut Vec<SyntaxPart>,
    captures: &mut Captures,
) {
    match node.kind {
        SyntaxKind::Paragraph => {
            captures.block(source, node.span, TEXT);
        }
        SyntaxKind::Heading { setext, .. } => {
            captures.block(source, node.span, TITLE);
            if setext
                && let Some(marker) = node
                    .read(fields)
                    .parts
                    .iter()
                    .find(|part| part.role == SyntaxRole::Marker)
            {
                let paragraph = Span::new(node.span.start, marker.span.start);
                captures.emit(paragraph, TEXT);
                captures.emit(paragraph, TITLE);
            }
        }
        SyntaxKind::ThematicBreak => {
            captures.block(source, node.span, TITLE);
        }
        SyntaxKind::Code { fenced: false } => {
            captures.container(node.lines().iter().copied());
            let end = trailing_blank_lines(source, node.span.end);
            let span = Span::new(node.span.start, end);
            captures.block(source, span, TEXT);
        }
        SyntaxKind::Quote | SyntaxKind::Alert => {
            if let Some(lines) = node.container_lines() {
                captures.container(lines);
            }
            if let Some(marker) = node
                .read(fields)
                .parts
                .iter()
                .find(|part| part.role == SyntaxRole::Marker)
            {
                let mut end = marker.span.end;
                if source.as_bytes().get(end).is_some_and(is_space) {
                    end += 1;
                }
                captures.emit(Span::new(node.span.start, end), PUNCTUATION);
            }
        }
        SyntaxKind::ListItem => {
            if let Some(lines) = node.container_lines() {
                captures.container(lines);
            }
            if let Some(marker) = node
                .read(fields)
                .parts
                .iter()
                .find(|part| part.role == SyntaxRole::Marker)
            {
                let mut end = marker.span.end;
                while source.as_bytes().get(end).is_some_and(is_space) {
                    end += 1;
                }
                captures.emit(Span::new(marker.span.start, end), LIST_MARKER);
            }
        }
        SyntaxKind::Table => {
            captures.block(source, node.span, TEXT);
            project_table(source, node, fields, captures);
            return;
        }
        SyntaxKind::LinkDefinition => {
            captures.block(source, node.span, LINK_TEXT);
            if let Some(span) = destination(source, node.read(fields).parts) {
                captures.emit(span, LINK_URI);
            }
            // Escapes and entities inside definition fields have no Zed captures.
            return;
        }
        SyntaxKind::Link { image, reference } => {
            project_link(source, node, fields, image, reference, captures);
            return;
        }
        SyntaxKind::Autolink if node.span.text(source).starts_with('<') => {
            captures.emit(node.span, LINK_URI);
        }
        SyntaxKind::Code { fenced: true } => project_fence(source, &node.read(fields), captures),
        SyntaxKind::FootnoteReference => {
            captures.emit(node.span, LINK_TEXT);
            captures.emit(Span::new(node.span.start + 1, node.span.end - 1), LINK_TEXT);
        }
        SyntaxKind::Emphasis => captures.emit(node.span, EMPHASIS),
        SyntaxKind::Strong => captures.emit(node.span, STRONG),
        SyntaxKind::Delete => captures.emit(node.span, STRIKETHROUGH),
        SyntaxKind::CodeSpan => captures.emit(node.span, LITERAL),
        SyntaxKind::Text
        | SyntaxKind::Blank
        | SyntaxKind::HardBreak
        | SyntaxKind::SoftBreak
        | SyntaxKind::Escape
        | SyntaxKind::Entity
        | SyntaxKind::InlineHtml => return,
        _ => {}
    }

    node.for_each_child(|child| project_node(source, &child, fields, captures));
}

fn project_table(
    source: &str,
    table: &SyntaxCursor<'_>,
    fields: &mut Vec<SyntaxPart>,
    captures: &mut Captures,
) {
    let mut row_fields = Vec::new();
    table.for_each_child(|row| {
        let mut pipes = row
            .read(&mut row_fields)
            .parts
            .iter()
            .filter(|part| part.role == SyntaxRole::Marker)
            .peekable();
        row.for_each_child(|cell| {
            while let Some(pipe) = pipes.next_if(|part| part.span.start < cell.span.start) {
                captures.emit(pipe.span, PUNCTUATION);
            }
            project_node(source, &cell, fields, captures);
        });
        for pipe in pipes {
            captures.emit(pipe.span, PUNCTUATION);
        }
        // The delimiter line belongs to the table between the header and body.
        if let SyntaxKind::Row { header: true } = row.kind
            && let Some(part) = table
                .read(fields)
                .parts
                .iter()
                .find(|p| p.role == SyntaxRole::Separator)
        {
            for (offset, byte) in part.span.text(source).as_bytes().iter().enumerate() {
                if matches!(byte, b'|' | b'-') {
                    let start = part.span.start + offset;
                    captures.emit(Span::new(start, start + 1), PUNCTUATION);
                }
            }
        }
    });
}

fn project_fence(source: &str, node: &SyntaxView<'_, '_>, captures: &mut Captures) {
    let mut markers = node
        .parts
        .iter()
        .filter(|part| part.role == SyntaxRole::Marker);
    if let Some(opening) = markers.next() {
        captures.emit(Span::new(node.span.start, opening.span.end), EMBEDDED);
    }
    if let Some(info) = node.parts.iter().find(|part| part.role == SyntaxRole::Info) {
        captures.emit(info.span, EMBEDDED);
    }
    if let Some(closing) = markers.next() {
        let line_start = source.as_bytes()[..closing.span.start]
            .iter()
            .rposition(|byte| matches!(byte, b'\r' | b'\n'))
            .map_or(0, |position| position + 1);
        let start = captures.prefix_end(line_start);
        captures.emit(
            Span::new(start.min(closing.span.start), closing.span.end),
            EMBEDDED,
        );
    }
}

fn project_link(
    source: &str,
    node: &SyntaxCursor<'_>,
    fields: &mut Vec<SyntaxPart>,
    image: bool,
    reference: Option<ReferenceKind>,
    captures: &mut Captures,
) {
    captures.emit(node.span, LINK_TEXT);
    let parts = node.read(fields).parts;
    let label = parts.iter().find(|part| part.role == SyntaxRole::Label);
    if !image && let Some(label) = label {
        captures.emit(label.span, LINK_TEXT);
    }
    let brackets = label.and_then(|label| {
        let mut markers = parts
            .iter()
            .filter(|part| part.role == SyntaxRole::Marker && part.span.start > label.span.end);
        Some((markers.next()?.span, markers.next_back()?.span))
    });
    let target = if reference.is_none() && label.is_some() {
        destination(source, parts)
    } else {
        None
    };

    // Children contribute to the label before the destination or reference.
    node.for_each_child(|child| project_node(source, &child, fields, captures));
    match (reference, brackets) {
        (Some(ReferenceKind::Full), Some((open, close))) => {
            captures.emit(Span::new(open.start, close.end), LINK_TEXT);
        }
        (None, _) => {
            if let Some((open, _)) = brackets {
                captures.emit(open, LINK_URI);
            }
            if let Some(target) = target {
                captures.emit(target, LINK_URI);
            }
            if let Some((_, close)) = brackets {
                captures.emit(close, LINK_URI);
            }
        }
        _ => {}
    }
}

fn destination(source: &str, parts: &[SyntaxPart]) -> Option<Span> {
    let mut destination = parts.iter().filter(|part| {
        part.role == SyntaxRole::Destination
            || part.role == SyntaxRole::Marker && matches!(part.span.text(source), "<" | ">")
    });
    let first = destination.next()?;
    let last = destination.next_back().unwrap_or(first);
    Some(Span::new(first.span.start, last.span.end))
}

fn trailing_blank_lines(source: &str, mut end: usize) -> usize {
    let bytes = source.as_bytes();
    while end < bytes.len() {
        let mut cursor = end;
        while bytes.get(cursor).is_some_and(is_space) {
            cursor += 1;
        }
        match bytes.get(cursor) {
            Some(b'\r') if bytes.get(cursor + 1) == Some(&b'\n') => end = cursor + 2,
            Some(b'\r' | b'\n') => end = cursor + 1,
            None => return cursor,
            _ => break,
        }
    }
    end
}

fn is_space(byte: &u8) -> bool {
    matches!(byte, b' ' | b'\t')
}
