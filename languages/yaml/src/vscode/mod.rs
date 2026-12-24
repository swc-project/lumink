//! Build the enclosing regions first so each token's scopes follow its parents.

use std::cmp::Reverse;

use crate::{
    parser::{self, CollectionKind, Event, EventKind, Sink},
    token::{self, Kind},
};
use lumink_core::{ByteRange, InvalidOutput, VscodeSyntax};
use scope_ids::{Builder, Scopes, scopes};
use structure::{Structure, SyntaxEvent};

mod layer;
mod structure;
mod tag;

lumink_scope_macros::scope_catalog!(crate::vscode);

#[derive(Clone, Copy, Default)]
struct Context {
    has_escapes: bool,
    multiline: bool,
    flow: bool,
    mapping: bool,
    reserved_word: Option<tag::ReservedWord>,
    version: Option<tag::Version>,
    is_key: bool,
}

fn line_breaks(token: &str) -> impl Iterator<Item = usize> + '_ {
    token
        .bytes()
        .enumerate()
        .filter_map(|(i, b)| matches!(b, b'\r' | b'\n').then_some(i))
}

fn indices(range: ByteRange) -> std::ops::Range<usize> {
    range.start as usize..range.end as usize
}

#[derive(Default)]
struct Writer<'a> {
    source: &'a str,
    structure: Structure,
    cursor: u32,
    document: bool,
    continuation_depth: Option<usize>,
    facts: Vec<(Kind, ByteRange, Context)>,
}

impl Writer<'_> {
    fn begin(&mut self, at: u32) {
        if !self.document {
            self.structure
                .visit(self.source, SyntaxEvent::DocumentStart, at, at, false);
            self.document = true;
        }
    }

    fn end(&mut self, at: u32) {
        if self.document {
            self.structure
                .visit(self.source, SyntaxEvent::DocumentEnd, at, at, false);
            self.document = false;
        }
    }

    // After a misplaced dash the grammar stays in a plain scalar, even
    // when the parser opens a compact mapping or sequence on that line.
    #[cold]
    fn continuation(&mut self, event: &Event, mut depth: usize) -> bool {
        match event.kind {
            EventKind::CollectionStart { .. } => depth += 1,
            EventKind::CollectionEnd if depth > 0 => depth -= 1,
            EventKind::SequenceEntry | EventKind::CollectionEnd | EventKind::Comment
                if depth == 0 =>
            {
                self.continuation_depth = None;
                let text = &self.source[self.cursor as usize..event.span.start as usize];
                let mut len = text.trim_end_matches([' ', '\t', '\r', '\n']).len();
                if len == 0 && event.kind != EventKind::Comment {
                    len = text.find(['\r', '\n']).unwrap_or(text.len());
                }
                let end = self.cursor + len as u32;
                self.structure
                    .continuation(self.source, self.cursor, end, |range, context| {
                        let kind = token::plain_scalar(&self.source[indices(range)]);
                        self.facts.push((kind, range, context));
                    });
                self.cursor = end;
                return false;
            }
            _ => {}
        }
        self.continuation_depth = Some(depth);
        true
    }
}

impl Sink for Writer<'_> {
    fn event(&mut self, event: Event) {
        let start = event.span.start;
        let end = event.span.end;
        if let Some(depth) = self.continuation_depth
            && self.continuation(&event, depth)
        {
            return;
        }
        if self.cursor < start {
            self.structure.gap(self.source, self.cursor, start);
        }
        self.cursor = end;
        match event.kind {
            EventKind::SequenceEntry if self.structure.misplaced_entry(self.source, event.span) => {
                self.continuation_depth = Some(0);
                return;
            }
            EventKind::DocumentStart => {
                self.end(start);
                self.begin(start);
            }
            EventKind::DocumentEnd => self.end(start),
            EventKind::Directive | EventKind::Comment => {}
            _ => self.begin(start),
        }

        // The closing bracket belongs to the collection being closed.
        // Opening delimiters and other tokens use the updated context.
        let closing = event.kind == EventKind::CollectionEnd;
        let before = closing.then(|| self.structure.context());
        if let Some(transition) = transition(&event) {
            self.structure
                .visit(self.source, transition, start, end, event.is_key);
        }
        if let Some(kind) = token::classify(self.source, &event) {
            let mut context = before.unwrap_or_else(|| self.structure.context());
            if let EventKind::Scalar(scalar) = event.kind {
                context.multiline = scalar.multiline;
                context.has_escapes = scalar.has_escapes;
            }
            self.facts.push((kind, event.span, context));
        }
    }
}

/// TextMate also has implicit document boundaries and whitespace transitions.
/// The syntax parser reports only explicit markers and source-backed nodes.
fn transition(event: &Event) -> Option<SyntaxEvent> {
    Some(match event.kind {
        EventKind::Directive => SyntaxEvent::Directive,
        EventKind::Comment => SyntaxEvent::Comment,
        EventKind::CollectionStart { kind, style } => SyntaxEvent::CollectionStart {
            mapping: kind == CollectionKind::Mapping,
            style,
        },
        EventKind::CollectionEnd => SyntaxEvent::CollectionEnd,
        EventKind::Scalar(scalar) => SyntaxEvent::Scalar(scalar),
        EventKind::BlockBody(body) => SyntaxEvent::BlockBody(body),
        EventKind::BlockHeader => SyntaxEvent::BlockHeader,
        EventKind::MappingKey => SyntaxEvent::MappingKey,
        EventKind::MappingValue => SyntaxEvent::MappingValue,
        EventKind::FlowEntry => SyntaxEvent::FlowEntry,
        EventKind::Tag | EventKind::Anchor | EventKind::Alias if event.is_key => {
            SyntaxEvent::KeyProperty
        }
        EventKind::Tag
        | EventKind::Anchor
        | EventKind::Alias
        | EventKind::SequenceEntry
        | EventKind::DocumentStart
        | EventKind::DocumentEnd => return None,
    })
}

pub(super) fn project(source: &str) -> Result<VscodeSyntax, InvalidOutput> {
    let size = u32::try_from(source.len()).map_err(|_| InvalidOutput::SourceTooLarge)?;
    let start = parser::bom_len(source) as u32;
    let mut writer = Writer {
        source,
        structure: Structure::new(start),
        cursor: start,
        ..Writer::default()
    };
    parser::parse_with(source, &mut writer);
    writer.structure.gap(source, writer.cursor, size);
    writer.end(size);
    writer
        .structure
        .visit(source, SyntaxEvent::StreamEnd, size, size, false);

    let (mut builder, contexts) = writer.structure.into_parts(size);
    let mut contexts = contexts.peekable();
    let mut push = |range: ByteRange, scopes: Scopes| {
        if range.is_empty() || scopes.is_empty() {
            return;
        }
        while let Some((region, names)) = contexts
            .next_if(|(r, _)| (r.start, Reverse(r.end)) <= (range.start, Reverse(range.end)))
        {
            builder.push_layer(region, names);
        }
        builder.push_layer(range, scopes);
    };
    for (kind, range, context) in writer.facts {
        layer::write(source, kind, range, context, &mut push);
    }
    for (range, scopes) in contexts {
        builder.push_layer(range, scopes);
    }
    builder.finish(source)
}
