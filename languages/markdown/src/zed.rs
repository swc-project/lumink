//! Project Markdown source structure into Zed's Markdown capture vocabulary.

use std::{cmp::Reverse, collections::HashMap};

use crate::parser::{
    ReferenceKind, SourceLine, Span, SyntaxCursor, SyntaxKind, SyntaxPart, SyntaxRole, SyntaxView,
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

pub(crate) fn project(source: &str, root: &SyntaxCursor<'_>) -> Vec<Capture> {
    let mut captures = Vec::new();
    let mut continuations = HashMap::new();
    let mut fields = Vec::new();
    root.for_each_child(|block| {
        continuations.clear();
        // Prefixes on subsequent lines are known as soon as the enclosing container
        // is visited. A later sibling can only contribute after its own first line.
        let first = captures.len();
        project_node(
            source,
            &block,
            &mut continuations,
            &mut fields,
            &mut captures,
        );
        for (&start, &end) in &continuations {
            emit(Span::new(start, end), PUNCTUATION, &mut captures);
        }
        // A continuation is on a later physical line of its top-level block.
        // Capture starts therefore stay in this block, including extended block spans.
        captures[first..].sort_by_key(|capture| (capture.range.start, Reverse(capture.range.end)));
    });
    captures
}

fn project_node(
    source: &str,
    node: &SyntaxCursor<'_>,
    continuations: &mut HashMap<usize, usize>,
    fields: &mut Vec<SyntaxPart>,
    captures: &mut Vec<Capture>,
) {
    match node.kind {
        SyntaxKind::Paragraph | SyntaxKind::Table => {
            emit(block_span(source, node.span, continuations), TEXT, captures);
        }
        SyntaxKind::Heading { setext, .. } => {
            emit(
                block_span(source, node.span, continuations),
                TITLE,
                captures,
            );
            if setext
                && let Some(marker) = node
                    .read(fields)
                    .parts
                    .iter()
                    .find(|part| part.role == SyntaxRole::Marker)
            {
                let paragraph = Span::new(node.span.start, marker.span.start);
                emit(paragraph, TEXT, captures);
                emit(paragraph, TITLE, captures);
            }
        }
        SyntaxKind::ThematicBreak => {
            emit(
                block_span(source, node.span, continuations),
                TITLE,
                captures,
            );
        }
        SyntaxKind::Code { fenced: false } => {
            collect_continuations(node.lines().iter().copied(), continuations);
            let end = trailing_blank_lines(source, node.span.end);
            let span = Span::new(node.span.start, end);
            emit(block_span(source, span, continuations), TEXT, captures);
        }
        SyntaxKind::Quote | SyntaxKind::Alert => {
            if let Some(lines) = node.container_lines() {
                collect_continuations(lines, continuations);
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
                emit(Span::new(node.span.start, end), PUNCTUATION, captures);
            }
        }
        SyntaxKind::ListItem => {
            if let Some(lines) = node.container_lines() {
                collect_continuations(lines, continuations);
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
                emit(Span::new(marker.span.start, end), LIST_MARKER, captures);
            }
        }
        SyntaxKind::Row { .. } => {
            for part in node
                .read(fields)
                .parts
                .iter()
                .filter(|part| part.role == SyntaxRole::Marker)
            {
                emit(part.span, PUNCTUATION, captures);
            }
        }
        SyntaxKind::LinkDefinition => {
            emit(
                block_span(source, node.span, continuations),
                LINK_TEXT,
                captures,
            );
            emit_destination(source, node.read(fields).parts, captures);
            // Escapes and entities inside definition fields have no Zed captures.
            return;
        }
        SyntaxKind::Link { image, reference } => {
            project_link(
                source,
                node.span,
                node.read(fields).parts,
                image,
                reference,
                captures,
            );
        }
        SyntaxKind::Autolink if node.span.text(source).starts_with('<') => {
            emit(node.span, LINK_URI, captures);
        }
        SyntaxKind::Code { fenced: true } => {
            project_fence(source, &node.read(fields), continuations, captures)
        }
        SyntaxKind::FootnoteReference => {
            emit(node.span, LINK_TEXT, captures);
            emit(
                Span::new(node.span.start + 1, node.span.end - 1),
                LINK_TEXT,
                captures,
            );
        }
        SyntaxKind::Emphasis => emit(node.span, EMPHASIS, captures),
        SyntaxKind::Strong => emit(node.span, STRONG, captures),
        SyntaxKind::Delete => emit(node.span, STRIKETHROUGH, captures),
        SyntaxKind::CodeSpan => emit(node.span, LITERAL, captures),
        SyntaxKind::Text
        | SyntaxKind::Blank
        | SyntaxKind::HardBreak
        | SyntaxKind::SoftBreak
        | SyntaxKind::Escape
        | SyntaxKind::Entity
        | SyntaxKind::InlineHtml => return,
        _ => {}
    }

    if node.kind == SyntaxKind::Table {
        for part in node
            .read(fields)
            .parts
            .iter()
            .filter(|part| part.role == SyntaxRole::Separator)
        {
            for (offset, byte) in part.span.text(source).as_bytes().iter().enumerate() {
                if matches!(byte, b'|' | b'-') {
                    let start = part.span.start + offset;
                    emit(Span::new(start, start + 1), PUNCTUATION, captures);
                }
            }
        }
    }
    node.for_each_child(|child| project_node(source, &child, continuations, fields, captures));
}

fn block_span(source: &str, span: Span, continuations: &HashMap<usize, usize>) -> Span {
    // The Zed block query includes the final line ending and the next container prefix.
    let end = span.end
        + match &source.as_bytes()[span.end..] {
            [b'\r', b'\n', ..] => 2,
            [b'\r' | b'\n', ..] => 1,
            _ => 0,
        };
    Span::new(span.start, continuations.get(&end).copied().unwrap_or(end))
}

fn collect_continuations(
    lines: impl Iterator<Item = SourceLine>,
    continuations: &mut HashMap<usize, usize>,
) {
    for line in lines.skip(1).filter(|line| !line.lazy) {
        if line.raw.start < line.content.start {
            continuations
                .entry(line.raw.start)
                .and_modify(|end| *end = (*end).max(line.content.start))
                .or_insert(line.content.start);
        }
    }
}

fn project_fence(
    source: &str,
    node: &SyntaxView<'_, '_>,
    continuations: &HashMap<usize, usize>,
    captures: &mut Vec<Capture>,
) {
    let mut markers = node
        .parts
        .iter()
        .filter(|part| part.role == SyntaxRole::Marker);
    if let Some(opening) = markers.next() {
        emit(
            Span::new(node.span.start, opening.span.end),
            EMBEDDED,
            captures,
        );
    }
    if let Some(info) = node.parts.iter().find(|part| part.role == SyntaxRole::Info) {
        emit(info.span, EMBEDDED, captures);
    }
    if let Some(closing) = markers.next() {
        let line_start = source.as_bytes()[..closing.span.start]
            .iter()
            .rposition(|byte| matches!(byte, b'\r' | b'\n'))
            .map_or(0, |position| position + 1);
        let start = continuations
            .get(&line_start)
            .copied()
            .unwrap_or(line_start);
        emit(
            Span::new(start.min(closing.span.start), closing.span.end),
            EMBEDDED,
            captures,
        );
    }
}

fn project_link(
    source: &str,
    envelope: Span,
    parts: &[SyntaxPart],
    image: bool,
    reference: Option<ReferenceKind>,
    captures: &mut Vec<Capture>,
) {
    emit(envelope, LINK_TEXT, captures);
    let Some(label) = parts.iter().find(|part| part.role == SyntaxRole::Label) else {
        return;
    };
    if !image {
        emit(label.span, LINK_TEXT, captures);
    }
    if reference.is_none() {
        emit_destination(source, parts, captures);
    }
    // The label's closing bracket starts at label.span.end.
    let mut markers = parts
        .iter()
        .filter(|part| part.role == SyntaxRole::Marker && part.span.start > label.span.end);
    if let (Some(open), Some(close)) = (markers.next(), markers.next_back()) {
        match reference {
            Some(ReferenceKind::Full) => emit(
                Span::new(open.span.start, close.span.end),
                LINK_TEXT,
                captures,
            ),
            None => {
                emit(open.span, LINK_URI, captures);
                emit(close.span, LINK_URI, captures);
            }
            _ => {}
        }
    }
}

fn emit_destination(source: &str, parts: &[SyntaxPart], captures: &mut Vec<Capture>) {
    let mut destination = parts.iter().filter(|part| {
        part.role == SyntaxRole::Destination
            || part.role == SyntaxRole::Marker && matches!(part.span.text(source), "<" | ">")
    });
    if let Some(first) = destination.next() {
        let last = destination.next_back().unwrap_or(first);
        emit(
            Span::new(first.span.start, last.span.end),
            LINK_URI,
            captures,
        );
    }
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

fn emit(span: Span, kind: CaptureId, captures: &mut Vec<Capture>) {
    if span.start < span.end {
        captures.push(Capture {
            // Lumink checks that the source fits u32 before collection.
            range: (span.start as u32..span.end as u32).into(),
            kind,
        });
    }
}
