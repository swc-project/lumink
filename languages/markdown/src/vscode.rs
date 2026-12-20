//! Project Markdown source structure into ordered VS Code scope stacks.
//!
//! Contexts are emitted before their children. Physical-line prefixes stay
//! outside nested contexts, as they do in the bundled Markdown grammar.

use std::{cmp::Reverse, ops::Range};

use crate::parser::{
    SourceLine, Span, SyntaxCursor, SyntaxKind, SyntaxPart, SyntaxRole, SyntaxView,
};
use lumink_core::{ByteRange, InvalidOutput, VscodeSyntax};
use scope_ids::{Builder, Scopes, scopes};

lumink_scope_macros::scope_catalog!(crate::vscode);

const ROOT: Scopes = scopes!("text.html.markdown");
const PARAGRAPH: Scopes = scopes!("meta.paragraph.markdown");
const QUOTE: Scopes = scopes!("markup.quote.markdown");
const LIST_UNORDERED: Scopes = scopes!("markup.list.unnumbered.markdown");
const LIST_ORDERED: Scopes = scopes!("markup.list.numbered.markdown");
const HEADING: Scopes = scopes!("markup.heading.markdown");
const SECTION: Scopes = scopes!("entity.name.section.markdown");
const LINK_TITLE: Scopes = scopes!("string.other.link.title.markdown");
const IMAGE_TITLE: Scopes = scopes!("string.other.link.description.markdown");
const URL: Scopes = scopes!("markup.underline.link.markdown");
const IMAGE_URL: Scopes = scopes!("markup.underline.link.image.markdown");
const TITLE: Scopes = scopes!("string.other.link.description.title.markdown");
const REFERENCE: Scopes = scopes!("constant.other.reference.link.markdown");

#[derive(Clone, Copy)]
struct Context<'a> {
    lines: &'a [SourceLine],
    item: bool,
    parent_lines: Option<&'a [SourceLine]>,
}

#[derive(Clone, Copy, Default)]
struct Frame<'a> {
    parent: Option<SyntaxKind>,
    context: Option<Context<'a>>,
    in_table: bool,
    carried_list: bool,
}

pub(crate) fn project(
    source: &str,
    root: &SyntaxCursor<'_>,
) -> Result<VscodeSyntax, InvalidOutput> {
    let mut projection = Projection {
        source,
        lines: root.lines(),
        layers: Layers::default(),
    };
    projection
        .layers
        .builder
        .push_layer((0..source.len() as u32).into(), ROOT);
    projection.visit(*root, Frame::default(), &mut Scratch::default());
    projection.layers.builder.finish(source)
}

struct Projection<'a> {
    source: &'a str,
    lines: &'a [SourceLine],
    layers: Layers,
}

type Layer = (ByteRange, Scopes);

// The parser supplies physical fragments, fields and children in source
// order, but a later line of a parent can follow a child on the first line.
// Keep one cursor per open stream and consume its prefix as children arrive.
#[derive(Default)]
struct Layers {
    builder: Builder,
    entries: Vec<Layer>,
    streams: Vec<Stream>,
}

struct Stream {
    remaining: Range<usize>,
    // First pending byte in this stream or any of its ancestors.
    next: u32,
}

impl Layers {
    fn defer(&mut self) {
        let first = self.streams.last().map_or(0, |s| s.remaining.end);
        if first < self.entries.len() {
            let start = self.entries[first].0.start;
            let next = self.streams.last().map_or(start, |s| s.next.min(start));
            self.streams.push(Stream {
                remaining: first..self.entries.len(),
                next,
            });
        }
    }

    fn finish(&mut self, depth: usize) {
        while self.streams.len() > depth {
            let stream = self.streams.pop().unwrap();
            for index in stream.remaining {
                self.emit(self.entries[index]);
            }
        }
        self.entries
            .truncate(self.streams.last().map_or(0, |s| s.remaining.end));
    }

    fn emit(&mut self, (range, scopes): Layer) {
        if self.streams.last().is_some_and(|s| s.next <= range.start) {
            self.before(self.streams.len() - 1, range);
        }
        self.builder.push_layer(range, scopes);
    }

    fn before(&mut self, i: usize, range: ByteRange) {
        let mut next = u32::MAX;
        while !self.streams[i].remaining.is_empty() {
            let (outer, names) = self.entries[self.streams[i].remaining.start];
            if (outer.start, Reverse(outer.end)) > (range.start, Reverse(range.end)) {
                next = outer.start;
                break;
            }
            self.streams[i].remaining.start += 1;
            if i != 0 && self.streams[i - 1].next <= outer.start {
                self.before(i - 1, outer);
            }
            self.builder.push_layer(outer, names);
        }
        if i != 0 {
            if self.streams[i - 1].next <= range.start {
                self.before(i - 1, range);
            }
            next = next.min(self.streams[i - 1].next);
        }
        self.streams[i].next = next;
    }
}

#[derive(Default)]
struct Scratch {
    fields: Vec<SyntaxPart>,
    container_lines: Vec<Vec<SourceLine>>,
}

impl Projection<'_> {
    fn visit(&mut self, node: SyntaxCursor<'_>, mut frame: Frame<'_>, scratch: &mut Scratch) {
        match node.kind {
            SyntaxKind::Text => return self.literal_punctuation(&node),
            SyntaxKind::HardBreak | SyntaxKind::SoftBreak | SyntaxKind::Blank => return,
            SyntaxKind::Table => frame.in_table = self.is_table(&node),
            _ => {}
        }
        let lines = node.container_lines().map(|iter| {
            let mut buffer = scratch.container_lines.pop().unwrap_or_default();
            buffer.extend(iter);
            buffer
        });
        let depth = self.layers.streams.len();
        self.node(
            &node,
            frame,
            lines.as_deref().unwrap_or_default(),
            &mut scratch.fields,
        );
        self.layers.defer();
        let context = match lines.as_deref() {
            Some(lines) => Some(Context {
                lines,
                item: node.kind == SyntaxKind::ListItem,
                parent_lines: frame.context.map(|outer| outer.lines),
            }),
            None => frame.context,
        };
        let mut list_scope = None;
        node.for_each_child(|child| {
            let outer = self.layers.streams.len();
            let mut carried_list =
                matches!(node.kind, SyntaxKind::List { .. }) && frame.carried_list;
            if let Some(scope) = list_scope {
                let (began, continues) = self.carry_list(&child, context, scope);
                self.layers.defer();
                carried_list |= began;
                if !continues {
                    list_scope = None;
                }
            }
            if list_scope.is_none()
                && let SyntaxKind::List { ordered } = child.kind
            {
                list_scope = Some(if ordered {
                    LIST_ORDERED
                } else {
                    LIST_UNORDERED
                });
            }
            self.visit(
                child,
                Frame {
                    parent: Some(node.kind),
                    context,
                    in_table: frame.in_table,
                    carried_list,
                },
                scratch,
            );
            if self.layers.streams.len() > outer {
                self.layers.finish(outer);
            }
        });
        if self.layers.streams.len() > depth {
            self.layers.finish(depth);
        }
        if let Some(mut buffer) = lines {
            buffer.clear();
            scratch.container_lines.push(buffer);
        }
    }

    fn node(
        &mut self,
        node: &SyntaxCursor<'_>,
        frame: Frame<'_>,
        container_lines: &[SourceLine],
        fields: &mut Vec<SyntaxPart>,
    ) {
        let Frame {
            parent,
            context,
            in_table,
            carried_list,
        } = frame;
        match node.kind {
            SyntaxKind::Quote | SyntaxKind::Alert => {
                self.quote(&node.read(fields), context, container_lines)
            }
            SyntaxKind::ListItem => self.item(
                &node.read(fields),
                parent,
                context,
                carried_list,
                container_lines,
            ),
            SyntaxKind::Paragraph | SyntaxKind::Term => {
                self.fragments(node, PARAGRAPH);
            }
            SyntaxKind::Heading { level, setext } => {
                self.heading(&node.read(fields), level, setext, context)
            }
            SyntaxKind::ThematicBreak => {
                self.block(node, context, scopes!("meta.separator.markdown"))
            }
            SyntaxKind::Code { fenced } => {
                self.block(
                    node,
                    context,
                    if fenced {
                        scopes!("markup.fenced_code.block.markdown")
                    } else {
                        scopes!("markup.raw.block.markdown")
                    },
                );
                if fenced {
                    self.fence(node.read(fields).parts);
                }
            }
            SyntaxKind::Table => self.table(&node.read(fields), context, in_table),
            SyntaxKind::Row { .. } if in_table => {
                for part in node
                    .read(fields)
                    .parts
                    .iter()
                    .filter(|part| part.role == SyntaxRole::Marker)
                {
                    self.span(part.span, scopes!("punctuation.definition.table.markdown"));
                }
            }
            SyntaxKind::LinkDefinition => self.link_definition(&node.read(fields)),
            SyntaxKind::CodeSpan => self.delimited(
                &node.read(fields),
                scopes!("markup.inline.raw.string.markdown"),
                scopes!("punctuation.definition.raw.markdown"),
            ),
            SyntaxKind::Emphasis => self.delimited(
                &node.read(fields),
                scopes!("markup.italic.markdown"),
                scopes!("punctuation.definition.italic.markdown"),
            ),
            SyntaxKind::Strong => self.delimited(
                &node.read(fields),
                scopes!("markup.bold.markdown"),
                scopes!("punctuation.definition.bold.markdown"),
            ),
            SyntaxKind::Delete => self.delimited(
                &node.read(fields),
                scopes!("markup.strikethrough.markdown"),
                scopes!("punctuation.definition.strikethrough.markdown"),
            ),
            SyntaxKind::Link { image, reference } => {
                self.link(&node.read(fields), image, reference.is_some())
            }
            SyntaxKind::FootnoteReference => self.footnote(node),
            SyntaxKind::Escape => self.escape(node),
            SyntaxKind::Entity => self.entity(node),
            SyntaxKind::Html | SyntaxKind::InlineHtml => self.html_comment(node),
            SyntaxKind::Math { display } => self.math(
                &node.read(fields),
                display && context.is_none() && parent == Some(SyntaxKind::Document),
            ),
            SyntaxKind::Autolink => {
                let text = node.span.text(self.source);
                if text.starts_with('<') {
                    self.autolink(node, text);
                }
            }
            SyntaxKind::Text
            | SyntaxKind::Blank
            | SyntaxKind::Raw
            | SyntaxKind::Ignore
            | SyntaxKind::Cell
            | SyntaxKind::Document
            | SyntaxKind::List { .. }
            | SyntaxKind::DescriptionList
            | SyntaxKind::Description
            | SyntaxKind::FootnoteDefinition
            | SyntaxKind::FrontMatter
            | SyntaxKind::Row { .. }
            | SyntaxKind::Recovery(_)
            | SyntaxKind::HardBreak
            | SyntaxKind::SoftBreak => {}
        }
    }

    fn layer(&mut self, range: Range<usize>, scopes: Scopes) {
        if !range.is_empty() && !scopes.is_empty() {
            self.layers
                .entries
                .push(((range.start as u32..range.end as u32).into(), scopes));
        }
    }

    fn span(&mut self, span: Span, scopes: Scopes) {
        self.layer(span.start..span.end, scopes);
    }

    fn fragments(&mut self, node: &SyntaxCursor<'_>, scopes: Scopes) {
        // The first fragment encloses the node's first child. Only line
        // continuations can be interleaved with descendants.
        let mut fragments = node.fragments().filter(|f| {
            !f.is_empty() && !matches!(self.source.as_bytes().get(f.start), Some(b'\r' | b'\n'))
        });
        if let Some(first) = fragments.next() {
            self.layers
                .emit(((first.start as u32..first.end as u32).into(), scopes));
        }
        for fragment in fragments {
            self.layers
                .entries
                .push(((fragment.start as u32..fragment.end as u32).into(), scopes));
        }
        self.layers.defer();
    }

    fn field(&mut self, node: &SyntaxCursor<'_>, field: Span, scopes: Scopes) {
        // The parser separates physical content from line endings. Preserve
        // that split so a lazy continuation can leave its quote or list.
        for fragment in node.fragments_in(field) {
            if !matches!(
                self.source.as_bytes().get(fragment.start),
                Some(b'\r' | b'\n')
            ) {
                self.span(fragment, scopes);
            }
        }
    }

    fn carry_list(
        &mut self,
        node: &SyntaxCursor<'_>,
        context: Option<Context<'_>>,
        scope: Scopes,
    ) -> (bool, bool) {
        let source = self.source.as_bytes();
        let mut began = false;
        for range in block_line_ranges(self.lines, node.span, context) {
            if list_indent_end(source, range.start, range.end) == range.start
                && source[range.clone()]
                    .iter()
                    .any(|byte| !byte.is_ascii_whitespace())
            {
                return (began, false);
            }
            began = true;
            self.layer(range, scope);
        }
        (began, began)
    }

    fn quote(
        &mut self,
        node: &SyntaxView<'_, '_>,
        context: Option<Context<'_>>,
        lines: &[SourceLine],
    ) {
        let source = self.source;
        let mut markers = node
            .parts
            .iter()
            .filter(|part| part.role == SyntaxRole::Marker && part.span.text(source) == ">")
            .peekable();
        for line in lines {
            if line.lazy {
                continue;
            }
            while markers
                .peek()
                .is_some_and(|part| part.span.end <= line.raw.start)
            {
                markers.next();
            }
            let Some(marker) = markers.next_if(|part| part.span.start < line.ending.start) else {
                continue;
            };
            let start = prefix_start(context.map(|c| c.lines), line.raw.start);
            self.layer(start..line.ending.start, QUOTE);
            self.span(
                marker.span,
                scopes!("punctuation.definition.quote.begin.markdown"),
            );
        }
    }

    fn item(
        &mut self,
        node: &SyntaxView<'_, '_>,
        parent: Option<SyntaxKind>,
        context: Option<Context<'_>>,
        carried_list: bool,
        lines: &[SourceLine],
    ) {
        let Some(SyntaxKind::List { ordered }) = parent else {
            return;
        };
        let scope = if ordered {
            LIST_ORDERED
        } else {
            LIST_UNORDERED
        };
        let first = lines.first().map(|line| line.raw.start);
        for line in lines {
            if line.lazy {
                continue;
            }
            let mut start = prefix_start(context.map(|c| c.lines), line.raw.start);
            let outer = context.filter(|context| context.item);
            if carried_list || outer.is_some() {
                let base = outer.map_or(start, |context| {
                    prefix_start(context.parent_lines, line.raw.start)
                });
                // A nested item can start on the same line as its parent marker.
                start = start.max(list_indent_end(
                    self.source.as_bytes(),
                    base,
                    line.ending.start,
                ));
                if Some(line.raw.start) != first
                    && start == list_indent_end(self.source.as_bytes(), start, line.ending.start)
                {
                    continue;
                }
            }
            self.layer(start..line.ending.start, scope);
        }
        self.layers.defer();
        for part in node.parts {
            match part.role {
                SyntaxRole::Marker => self.span(
                    part.span,
                    scopes!("punctuation.definition.list.begin.markdown"),
                ),
                SyntaxRole::Task { checked } => {
                    let padding = self.source.as_bytes()[part.span.end..]
                        .iter()
                        .take_while(|byte| matches!(byte, b' ' | b'\t'))
                        .count();
                    self.span(
                        Span::new(part.span.start, part.span.end + padding),
                        PARAGRAPH,
                    );
                    if checked {
                        self.task(part.span);
                    }
                }
                _ => {}
            }
        }
    }

    fn task(&mut self, span: Span) {
        self.span(span, scopes!("meta.link.reference.markdown"));
        self.layer(
            span.start..span.start + 1,
            scopes!("punctuation.definition.link.title.begin.markdown"),
        );
        self.layer(span.start + 1..span.end - 1, LINK_TITLE);
        self.layer(
            span.end - 1..span.end,
            scopes!("punctuation.definition.link.title.end.markdown"),
        );
    }

    fn block(&mut self, node: &SyntaxCursor<'_>, context: Option<Context<'_>>, scopes: Scopes) {
        let mut lines = block_line_ranges(self.lines, node.span, context);
        if let Some(first) = lines.next() {
            self.layers
                .emit(((first.start as u32..first.end as u32).into(), scopes));
        }
        for range in lines {
            self.layer(range, scopes);
        }
        self.layers.defer();
    }

    fn heading(
        &mut self,
        node: &SyntaxView<'_, '_>,
        level: u8,
        setext: bool,
        context: Option<Context<'_>>,
    ) {
        let parts = node.parts;
        if setext {
            self.fragments(node, PARAGRAPH);
            for part in parts.iter().filter(|part| part.role == SyntaxRole::Marker) {
                self.span(
                    part.span,
                    if level == 1 {
                        scopes!("markup.heading.setext.1.markdown")
                    } else {
                        scopes!("markup.heading.setext.2.markdown")
                    },
                );
            }
            return;
        }
        let Some(opening) = parts.iter().find(|part| part.role == SyntaxRole::Marker) else {
            return;
        };
        self.block(node, context, HEADING);
        let level_scope: Scopes = match level {
            1 => scopes!("heading.1.markdown"),
            2 => scopes!("heading.2.markdown"),
            3 => scopes!("heading.3.markdown"),
            4 => scopes!("heading.4.markdown"),
            5 => scopes!("heading.5.markdown"),
            _ => scopes!("heading.6.markdown"),
        };
        self.layer(opening.span.start..node.span.end, level_scope);
        self.span(
            opening.span,
            scopes!("punctuation.definition.heading.markdown"),
        );
        if let Some(content) = node.heading_content() {
            self.field(node, content, SECTION);
        }
        for part in parts
            .iter()
            .filter(|part| part.role == SyntaxRole::Marker)
            .skip(1)
        {
            self.span(
                part.span,
                scopes!("punctuation.definition.heading.markdown"),
            );
        }
    }

    fn fence(&mut self, parts: &[SyntaxPart]) {
        for part in parts {
            match part.role {
                SyntaxRole::Marker => {
                    self.span(part.span, scopes!("punctuation.definition.markdown"))
                }
                SyntaxRole::Language => {
                    let end = parts
                        .iter()
                        .find(|p| p.role == SyntaxRole::Info)
                        .map_or(part.span.end, |p| p.span.end);
                    self.layer(part.span.start..end, scopes!("fenced_code.block.language"));
                }
                _ => {}
            }
        }
    }

    fn is_table(&self, node: &SyntaxCursor<'_>) -> bool {
        self.source.as_bytes().get(node.span.start) == Some(&b'|')
    }

    fn table(&mut self, node: &SyntaxView<'_, '_>, context: Option<Context<'_>>, in_table: bool) {
        let source = self.source.as_bytes();
        if !in_table {
            self.block(node, context, PARAGRAPH);
            return;
        }
        self.block(node, context, scopes!("markup.table.markdown"));
        for part in node
            .parts
            .iter()
            .filter(|part| part.role == SyntaxRole::Separator)
        {
            let mut cursor = part.span.start;
            while cursor < part.span.end {
                if source[cursor] == b'|' {
                    self.layer(
                        cursor..cursor + 1,
                        scopes!("punctuation.definition.table.markdown"),
                    );
                    cursor += 1;
                } else if matches!(source[cursor], b'-' | b':') {
                    let begin = cursor;
                    while cursor < part.span.end && matches!(source[cursor], b'-' | b':') {
                        cursor += 1;
                    }
                    self.layer(
                        begin..cursor,
                        scopes!("punctuation.separator.table.markdown"),
                    );
                } else {
                    cursor += 1;
                }
            }
        }
    }

    fn delimited(&mut self, node: &SyntaxView<'_, '_>, content: Scopes, marker: Scopes) {
        self.fragments(node, content);
        for part in node
            .parts
            .iter()
            .filter(|part| part.role == SyntaxRole::Marker)
        {
            self.span(part.span, marker);
        }
    }

    fn literal_punctuation(&mut self, node: &SyntaxCursor<'_>) {
        let source = self.source.as_bytes();
        if memchr::memchr2(b'<', b'&', &source[node.span.start..node.span.end]).is_none() {
            return;
        }
        for fragment in node.fragments() {
            for offset in memchr::memchr2_iter(b'<', b'&', &source[fragment.start..fragment.end]) {
                let start = fragment.start + offset;
                if source[start] == b'<' {
                    if source.get(start + 1).is_none_or(|byte| {
                        !byte.is_ascii_alphabetic() && !matches!(*byte, b'/' | b'?' | b'$' | b'!')
                    }) {
                        self.punctuation(start, scopes!("meta.other.valid-bracket.markdown"));
                    }
                    continue;
                }
                let mut end = start + 1;
                while end < fragment.end && source[end].is_ascii_alphanumeric() {
                    end += 1;
                }
                let invalid_name = end > start + 1 && end < fragment.end && source[end] == b';';
                self.punctuation(
                    start,
                    if invalid_name {
                        scopes!("invalid.illegal.ambiguous-ampersand.html")
                    } else {
                        scopes!("meta.other.valid-ampersand.markdown")
                    },
                );
            }
        }
    }

    fn punctuation(&mut self, start: usize, scopes: Scopes) {
        let start = start as u32;
        self.layers.emit(((start..start + 1).into(), scopes));
    }

    fn escape(&mut self, node: &SyntaxCursor<'_>) {
        let span = node.span;
        let escaped = self.source.as_bytes().get(span.start + 1);
        if escaped.is_some_and(|byte| b"-`*_#+.!(){}[]\\>".contains(byte)) {
            self.fragments(node, scopes!("constant.character.escape.markdown"));
        }
    }

    fn link(&mut self, node: &SyntaxView<'_, '_>, image: bool, reference: bool) {
        let scope: Scopes = match (image, reference) {
            (false, false) => scopes!("meta.link.inline.markdown"),
            (true, false) => scopes!("meta.image.inline.markdown"),
            (false, true) => scopes!("meta.link.reference.markdown"),
            (true, true) => scopes!("meta.image.reference.markdown"),
        };
        self.fragments(node, scope);
        let parts = node.parts;
        let mut markers = parts.iter().filter(|part| part.role == SyntaxRole::Marker);
        let Some(first) = markers.next() else { return };
        let open = if image {
            let Some(bracket) = markers.next() else {
                return;
            };
            Span::new(first.span.start, bracket.span.end)
        } else {
            first.span
        };
        let Some(close) = markers.next() else { return };
        self.span(
            open,
            if image {
                scopes!("punctuation.definition.link.description.begin.markdown")
            } else {
                scopes!("punctuation.definition.link.title.begin.markdown")
            },
        );
        let title = title_bounds(parts);
        for part in parts {
            match part.role {
                SyntaxRole::Label => self.field(
                    node,
                    part.span,
                    if image { IMAGE_TITLE } else { LINK_TITLE },
                ),
                SyntaxRole::Destination => {
                    self.field(node, part.span, if image { IMAGE_URL } else { URL })
                }
                SyntaxRole::Reference if part.span.start >= close.span.end => {
                    self.field(node, part.span, REFERENCE)
                }
                SyntaxRole::Title => self.field(node, part.span, TITLE),
                SyntaxRole::Marker if part.span == close.span => self.span(
                    close.span,
                    if image {
                        scopes!("punctuation.definition.link.description.end.markdown")
                    } else {
                        scopes!("punctuation.definition.link.title.end.markdown")
                    },
                ),
                SyntaxRole::Marker if part.span.start >= close.span.end => {
                    let marker = part;
                    let byte = self.source.as_bytes()[marker.span.start];
                    let title_start = title.is_some_and(|(start, _)| start == marker.span.end);
                    let title_end = title.is_some_and(|(_, end)| end == marker.span.start);
                    let scopes: Scopes = if title_start {
                        scopes!(
                            "string.other.link.description.title.markdown",
                            "punctuation.definition.string.begin.markdown"
                        )
                    } else if title_end {
                        scopes!(
                            "string.other.link.description.title.markdown",
                            "punctuation.definition.string.end.markdown"
                        )
                    } else {
                        match byte {
                            b'(' | b')' => scopes!("punctuation.definition.metadata.markdown"),
                            b'<' | b'>' => scopes!("punctuation.definition.link.markdown"),
                            b'[' | b']' if image => {
                                scopes!("punctuation.definition.constant.markdown")
                            }
                            b'[' => scopes!("punctuation.definition.constant.begin.markdown"),
                            b']' => scopes!("punctuation.definition.constant.end.markdown"),
                            _ => scopes!(),
                        }
                    };
                    self.span(marker.span, scopes);
                }
                _ => {}
            }
        }
    }

    fn autolink(&mut self, node: &SyntaxCursor<'_>, text: &str) {
        let email = text.contains('@') && !text.contains("://");
        let inet = ["<http://", "<https://", "<ftp://"]
            .iter()
            .any(|prefix| text.starts_with(prefix));
        if !email && !inet {
            return;
        }
        self.fragments(
            node,
            if email {
                scopes!("meta.link.email.lt-gt.markdown")
            } else {
                scopes!("meta.link.inet.markdown")
            },
        );
        let span = node.span;
        self.layer(
            span.start..span.start + 1,
            scopes!("punctuation.definition.link.markdown"),
        );
        self.layer(span.start + 1..span.end - 1, URL);
        if !email {
            self.layer(
                span.end - 1..span.end,
                scopes!("punctuation.definition.link.markdown"),
            );
        }
    }

    fn footnote(&mut self, node: &SyntaxCursor<'_>) {
        let span = node.span;
        self.fragments(node, scopes!("meta.link.reference.markdown"));
        self.layer(
            span.start..span.start + 1,
            scopes!("punctuation.definition.link.title.begin.markdown"),
        );
        self.layer(span.start + 1..span.end - 1, LINK_TITLE);
        self.layer(
            span.end - 1..span.end,
            scopes!("punctuation.definition.link.title.end.markdown"),
        );
    }

    fn link_definition(&mut self, node: &SyntaxView<'_, '_>) {
        self.fragments(node, scopes!("meta.link.reference.def.markdown"));
        let parts = node.parts;
        let source = self.source.as_bytes();
        let title = title_bounds(parts);
        for part in parts {
            match part.role {
                SyntaxRole::Label => self.field(node, part.span, REFERENCE),
                SyntaxRole::Separator => self.span(
                    part.span,
                    scopes!("punctuation.separator.key-value.markdown"),
                ),
                SyntaxRole::Destination => self.field(node, part.span, URL),
                SyntaxRole::Title => self.field(node, part.span, TITLE),
                SyntaxRole::Marker => {
                    let start = part.span.start;
                    let title_start = title.is_some_and(|(first, _)| first == part.span.end);
                    let title_end = title.is_some_and(|(_, last)| last == start);
                    if title_start || title_end {
                        self.span(
                            part.span,
                            if title_start {
                                scopes!(
                                    "string.other.link.description.title.markdown",
                                    "punctuation.definition.string.begin.markdown"
                                )
                            } else {
                                scopes!(
                                    "string.other.link.description.title.markdown",
                                    "punctuation.definition.string.end.markdown"
                                )
                            },
                        );
                    } else if matches!(source[start], b'[' | b']') {
                        self.span(
                            part.span,
                            scopes!("punctuation.definition.constant.markdown"),
                        );
                    } else if matches!(source[start], b'<' | b'>') {
                        self.span(part.span, scopes!("punctuation.definition.link.markdown"));
                    }
                }
                _ => {}
            }
        }
    }

    fn entity(&mut self, node: &SyntaxCursor<'_>) {
        let span = node.span;
        let text = span.text(self.source);
        let scope: Scopes = if text.starts_with("&#x") || text.starts_with("&#X") {
            scopes!("constant.character.entity.numeric.hexadecimal.html")
        } else if text.starts_with("&#") {
            scopes!("constant.character.entity.numeric.decimal.html")
        } else {
            match text {
                "&amp;" => scopes!("constant.character.entity.named.amp.html"),
                "&lt;" => scopes!("constant.character.entity.named.lt.html"),
                "&gt;" => scopes!("constant.character.entity.named.gt.html"),
                "&quot;" => scopes!("constant.character.entity.named.quot.html"),
                "&apos;" => scopes!("constant.character.entity.named.apos.html"),
                "&copy;" => scopes!("constant.character.entity.named.copy.html"),
                "&nbsp;" => scopes!("constant.character.entity.named.nbsp.html"),
                _ => return,
            }
        };
        self.fragments(node, scope);
        self.layer(
            span.start..span.start + 1,
            scopes!("punctuation.definition.entity.html"),
        );
        if !text.starts_with("&#") {
            self.layer(
                span.end - 1..span.end,
                scopes!("punctuation.definition.entity.html"),
            );
        }
    }

    fn html_comment(&mut self, node: &SyntaxCursor<'_>) {
        let span = node.span;
        let text = span.text(self.source).trim_end_matches(['\r', '\n']);
        let Some(body) = text.strip_prefix("<!--") else {
            return;
        };
        self.fragments(node, scopes!("comment.block.html"));
        self.layer(
            span.start..span.start + 4,
            scopes!("punctuation.definition.comment.html"),
        );
        if body.ends_with("-->") {
            let end = span.start + text.len();
            self.layer(end - 3..end, scopes!("punctuation.definition.comment.html"));
        }
    }

    fn math(&mut self, node: &SyntaxView<'_, '_>, block: bool) {
        let parts = node.parts;
        let mut markers = parts.iter().filter(|part| part.role == SyntaxRole::Marker);
        let Some(open) = markers.next() else { return };
        let Some(close) = markers.next() else { return };
        self.fragments(
            node,
            if block {
                scopes!("markup.math.block.markdown")
            } else {
                scopes!("markup.math.inline.markdown")
            },
        );
        self.span(
            open.span,
            scopes!("punctuation.definition.math.begin.markdown"),
        );
        let source = self.source.as_bytes();
        for fragment in node.fragments() {
            let start = fragment.start.max(open.span.end);
            let end = fragment.end.min(close.span.start);
            if start >= end {
                continue;
            }
            self.layer(start..end, scopes!("meta.embedded.math.markdown"));
            for (offset, byte) in source[start..end].iter().enumerate() {
                if matches!(*byte, b'+' | b'*' | b'/' | b'_' | b'^' | b'-') {
                    self.layer(
                        start + offset..start + offset + 1,
                        scopes!("punctuation.math.operator.latex"),
                    );
                }
            }
        }
        self.span(
            close.span,
            scopes!("punctuation.definition.math.end.markdown"),
        );
    }
}

fn block_line_ranges<'a>(
    lines: &'a [SourceLine],
    span: Span,
    context: Option<Context<'a>>,
) -> impl Iterator<Item = Range<usize>> {
    let first = lines.partition_point(|line| line.ending.end <= span.start);
    let parent_lines = context.map(|context| context.lines);
    lines[first..]
        .iter()
        .take_while(move |line| !span.is_empty() && line.raw.start < span.end)
        .map(move |line| {
            let end = span.end.min(line.raw.end);
            let start = prefix_start(parent_lines, line.raw.start);
            span.start.max(start).min(end)..end
        })
}

fn prefix_start(lines: Option<&[SourceLine]>, physical_start: usize) -> usize {
    let Some(lines) = lines else {
        return physical_start;
    };
    lines
        .binary_search_by_key(&physical_start, |line| line.raw.start)
        .map_or(physical_start, |index| lines[index].prefix().end)
}

fn list_indent_end(source: &[u8], start: usize, end: usize) -> usize {
    if source.get(start) == Some(&b'\t') {
        return start + 1;
    }
    let spaces = source[start..end]
        .iter()
        .take_while(|&&byte| byte == b' ')
        .take(4)
        .count();
    if spaces >= 2 { start + spaces } else { start }
}

fn title_bounds(parts: &[SyntaxPart]) -> Option<(usize, usize)> {
    let mut spans = parts.iter().filter(|part| part.role == SyntaxRole::Title);
    let first = spans.next()?.span;
    let last = spans.next_back().map_or(first, |part| part.span);
    Some((first.start, last.end))
}
