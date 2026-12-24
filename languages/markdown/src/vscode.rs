//! Project Markdown source structure into ordered VS Code scope stacks.
//!
//! Enter scopes as regions open and write leaves in source order.
//! Physical-line prefixes stay outside nested contexts.

mod runs;

use runs::Runs;

use std::ops::Range;

use crate::Input;
use crate::parser::{
    Event, EventKind, ReferenceKind, SourceLine, Span, SyntaxKind, SyntaxPart, SyntaxRole,
    span_text, trim,
};
use lumink_core::{InvalidOutput, VscodeSyntax};

type Scopes = &'static [&'static str];

const ROOT: Scopes = &["text.html.markdown"];
const PARAGRAPH: Scopes = &["meta.paragraph.markdown"];
const QUOTE: Scopes = &["markup.quote.markdown"];
const LIST_UNORDERED: Scopes = &["markup.list.unnumbered.markdown"];
const LIST_ORDERED: Scopes = &["markup.list.numbered.markdown"];
const HEADING: Scopes = &["markup.heading.markdown"];
const SECTION: Scopes = &["entity.name.section.markdown"];
const LINK_TITLE: Scopes = &["string.other.link.title.markdown"];
const IMAGE_TITLE: Scopes = &["string.other.link.description.markdown"];
const URL: Scopes = &["markup.underline.link.markdown"];
const IMAGE_URL: Scopes = &["markup.underline.link.image.markdown"];
const TITLE: Scopes = &["string.other.link.description.title.markdown"];
const REFERENCE: Scopes = &["constant.other.reference.link.markdown"];

#[derive(Clone, Copy)]
struct Context<'a> {
    lines: &'a [SourceLine],
    item: bool,
    parent_lines: Option<&'a [SourceLine]>,
}

struct Frame {
    depth: usize,
    kind: SyntaxKind,
    in_table: bool,
    carried_list: bool,
    list_scope: Option<Scopes>,
    container: bool,
}

// Events borrow their lines only during the callback. Keep projected rows
// for active quotes and list items, reusing the storage across siblings.
#[derive(Default)]
struct Containers {
    starts: Vec<(usize, bool)>,
    lines: Vec<SourceLine>,
}

impl Containers {
    fn enter(&mut self, event: Event<'_>) -> (Option<Context<'_>>, &[SourceLine]) {
        let parent = self.starts.last().copied();
        let outer = self.starts.iter().rev().nth(1).copied();
        let base = self.lines.len();
        if let Some(lines) = event.container_lines() {
            self.starts
                .push((base, event.kind == EventKind::Start(SyntaxKind::ListItem)));
            self.lines.extend(lines);
        }
        let (ancestors, current) = self.lines.split_at(base);
        let context = parent.map(|(start, item)| Context {
            lines: &ancestors[start..],
            item,
            parent_lines: outer.map(|(outer, _)| &ancestors[outer..start]),
        });
        (context, current)
    }

    fn leave(&mut self) {
        let (start, _) = self.starts.pop().unwrap();
        self.lines.truncate(start);
    }
}

pub(super) fn project(input: Input<'_, '_>) -> Result<VscodeSyntax, InvalidOutput> {
    let source = input.source;
    let mut projection = Projection {
        source,
        runs: Runs::new(source),
    };
    let mut state = Traversal::default();
    input.vscode(|event| projection.event(&event, &mut state));
    projection.runs.finish()
}

#[derive(Default)]
struct Traversal {
    stack: Vec<Frame>,
    containers: Containers,
    fields: Vec<SyntaxPart>,
    // Definitions and image descriptions have literal fields. Their
    // contents do not start nested inline scopes.
    literal_depth: usize,
}

struct Projection<'a> {
    source: &'a str,
    runs: Runs<'a>,
}

impl Projection<'_> {
    fn event(&mut self, event: &Event<'_>, state: &mut Traversal) {
        if state.literal_depth != 0 {
            match event.kind {
                EventKind::Start(_) => state.literal_depth += 1,
                EventKind::End(_) => state.literal_depth -= 1,
                EventKind::Token(_) => {}
            }
            return;
        }
        let kind = match event.kind {
            EventKind::Token(SyntaxKind::Text) => return self.literal_punctuation(event),
            EventKind::End(kind) => {
                let frame = state.stack.pop().unwrap();
                debug_assert_eq!(frame.kind, kind);
                self.runs.leave(frame.depth);
                if frame.container {
                    state.containers.leave();
                }
                return;
            }
            EventKind::Start(kind) | EventKind::Token(kind) => kind,
        };
        let depth = self.runs.depth();
        let (context, lines) = state.containers.enter(*event);
        let parent = state.stack.last_mut();
        let mut carried_list = false;
        let mut in_table = kind == SyntaxKind::Table && self.is_table(event);
        let parent_kind = parent.as_ref().map(|frame| frame.kind);
        if let Some(parent) = parent {
            in_table |= parent.in_table;
            carried_list = matches!(parent.kind, SyntaxKind::List { .. }) && parent.carried_list;
            if let Some(scope) = parent.list_scope {
                let (began, continues) = self.carry_list(event, context, scope);
                carried_list |= began;
                if !continues {
                    parent.list_scope = None;
                }
            }
            if parent.list_scope.is_none()
                && let SyntaxKind::List { ordered } = kind
            {
                parent.list_scope = Some(if ordered {
                    LIST_ORDERED
                } else {
                    LIST_UNORDERED
                });
            }
        }
        let fields = &mut state.fields;
        match kind {
            SyntaxKind::Document => {}
            SyntaxKind::Quote | SyntaxKind::Alert => {
                self.quote(event.parts(fields), context, lines)
            }
            SyntaxKind::ListItem => self.item(
                event.parts(fields),
                parent_kind,
                context,
                carried_list,
                lines,
            ),
            SyntaxKind::Paragraph | SyntaxKind::Term => {
                if context.is_some_and(|c| c.item) && event.surface_lines().len() > 1 {
                    self.list_paragraph(event);
                } else {
                    self.fragments(event, PARAGRAPH);
                }
            }
            SyntaxKind::Heading { level, setext } => {
                self.heading(event, event.parts(fields), level, setext, context)
            }
            SyntaxKind::ThematicBreak => self.block(event, context, &["meta.separator.markdown"]),
            SyntaxKind::Code { fenced } => {
                self.block(
                    event,
                    context,
                    if fenced {
                        &["markup.fenced_code.block.markdown"]
                    } else {
                        &["markup.raw.block.markdown"]
                    },
                );
                if fenced {
                    self.fence(event.parts(fields));
                }
            }
            SyntaxKind::Table => self.table(event, event.parts(fields), context, in_table),
            SyntaxKind::Row { .. } if in_table => {
                self.runs.fields(|row| {
                    for part in event.parts(fields) {
                        if part.role == SyntaxRole::Marker {
                            row.push(part.span, &["punctuation.definition.table.markdown"]);
                        }
                    }
                });
            }
            SyntaxKind::LinkDefinition => {
                self.link_definition(event, event.parts(fields));
                state.literal_depth = 1;
            }
            SyntaxKind::FrontMatter => {
                if let [open, close] = event.parts(fields)
                    && span_text(self.source, open.span) == "---"
                {
                    self.runs
                        .emit(open.span, &["punctuation.definition.begin.frontmatter"]);
                    self.runs
                        .emit(close.span, &["punctuation.definition.end.frontmatter"]);
                }
            }
            SyntaxKind::Emphasis => self.delimited(
                event,
                event.parts(fields),
                &["markup.italic.markdown"],
                &["punctuation.definition.italic.markdown"],
            ),
            SyntaxKind::Strong => self.delimited(
                event,
                event.parts(fields),
                &["markup.bold.markdown"],
                &["punctuation.definition.bold.markdown"],
            ),
            SyntaxKind::Delete => self.delimited(
                event,
                event.parts(fields),
                &["markup.strikethrough.markdown"],
                &["punctuation.definition.strikethrough.markdown"],
            ),
            SyntaxKind::Link { image, reference } => {
                // An unresolved shortcut with spaces is ordinary bracketed prose.
                // Its inline children still count, even for an image opener.
                let prose = reference == Some(ReferenceKind::Shortcut)
                    && span_text(self.source, event.span).contains(char::is_whitespace)
                    && event.reference_definition().is_none();
                if !prose {
                    self.link(event, event.parts(fields), image, reference.is_some());
                    if image {
                        state.literal_depth = 1;
                    }
                }
            }
            SyntaxKind::FootnoteReference => self.footnote(event),
            SyntaxKind::Entity => self.entity(event),
            SyntaxKind::Html | SyntaxKind::InlineHtml => self.html_comment(event),
            SyntaxKind::Math { display } => self.math(
                event,
                event.parts(fields),
                display && context.is_none() && parent_kind == Some(SyntaxKind::Document),
            ),
            SyntaxKind::Autolink => {
                let text = span_text(self.source, event.span);
                if text.starts_with('<') {
                    self.autolink(event, text);
                }
            }
            SyntaxKind::CodeSpan => self.code_span(event, event.parts(fields)),
            SyntaxKind::Escape => self.escape(event),
            SyntaxKind::Text
            | SyntaxKind::Blank
            | SyntaxKind::Raw
            | SyntaxKind::Ignore
            | SyntaxKind::Cell
            | SyntaxKind::List { .. }
            | SyntaxKind::DescriptionList
            | SyntaxKind::Description
            | SyntaxKind::FootnoteDefinition
            | SyntaxKind::Row { .. }
            | SyntaxKind::MdxEsm
            | SyntaxKind::MdxJsx
            | SyntaxKind::MdxExpression
            | SyntaxKind::MdxComment
            | SyntaxKind::Recovery(_)
            | SyntaxKind::HardBreak
            | SyntaxKind::SoftBreak => {}
        }

        if state.literal_depth == 0 && matches!(event.kind, EventKind::Start(_)) {
            state.stack.push(Frame {
                depth,
                kind,
                in_table,
                carried_list,
                list_scope: None,
                container: !lines.is_empty(),
            });
        } else {
            self.runs.leave(depth);
        }
    }

    fn fragments(&mut self, event: &Event<'_>, scopes: Scopes) {
        if event.surface_lines().len() == 1 {
            self.runs.enter(event.span, scopes);
        } else {
            self.runs
                .fields(|fields| fields.fragments(event, event.span, scopes));
        }
    }

    fn carry_list(
        &mut self,
        event: &Event<'_>,
        context: Option<Context<'_>>,
        scope: Scopes,
    ) -> (bool, bool) {
        let source = self.source.as_bytes();
        let mut began = false;
        let mut continues = true;
        self.runs.fields(|rows| {
            for range in block_line_ranges(event.surface_lines(), event.span, context) {
                if list_indent_end(source, range.start, range.end) == range.start
                    && source[range.start as usize..range.end as usize]
                        .iter()
                        .any(|byte| !byte.is_ascii_whitespace())
                {
                    continues = false;
                    break;
                }
                began = true;
                rows.push(range, scope);
            }
        });
        (began, began && continues)
    }

    fn quote(&mut self, parts: &[SyntaxPart], context: Option<Context<'_>>, lines: &[SourceLine]) {
        let source = self.source;
        let mut markers = parts
            .iter()
            .filter(|part| part.role == SyntaxRole::Marker && span_text(source, part.span) == ">")
            .peekable();
        self.runs.fields(|rows| {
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
                let Some(marker) = markers.next_if(|part| part.span.start < line.ending().start)
                else {
                    continue;
                };
                let start = prefix_start(context.map(|c| c.lines), line.raw.start);
                rows.push(start..marker.span.start, QUOTE);
                rows.push(
                    marker.span,
                    &[
                        "markup.quote.markdown",
                        "punctuation.definition.quote.begin.markdown",
                    ],
                );
                rows.push(marker.span.end..line.ending().start, QUOTE);
            }
        });
    }

    fn item(
        &mut self,
        parts: &[SyntaxPart],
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
        let outer = context.filter(|context| context.item);
        self.runs.fields(|rows| {
            for line in lines {
                let mut start = prefix_start(context.map(|c| c.lines), line.raw.start);
                if carried_list || outer.is_some() {
                    let base = outer.map_or(start, |context| {
                        prefix_start(context.parent_lines, line.raw.start)
                    });
                    // A nested item can start on the same line as its parent marker.
                    start = start.max(list_indent_end(
                        self.source.as_bytes(),
                        base,
                        line.ending().start,
                    ));
                }
                if (line.lazy || carried_list || outer.is_some())
                    && Some(line.raw.start) != first
                    && start == list_indent_end(self.source.as_bytes(), start, line.ending().start)
                {
                    continue;
                }
                rows.push(start..line.ending().start, scope);
            }
        });
        for part in parts {
            match part.role {
                SyntaxRole::Marker => self
                    .runs
                    .enter(part.span, &["punctuation.definition.list.begin.markdown"]),
                SyntaxRole::Task { checked } => {
                    let padding = self.source.as_bytes()[part.span.end as usize..]
                        .iter()
                        .take_while(|byte| matches!(byte, b' ' | b'\t'))
                        .count();
                    self.runs
                        .enter(part.span.start..part.span.end + padding as u32, PARAGRAPH);
                    if checked {
                        self.task(part.span);
                    }
                }
                _ => {}
            }
        }
    }

    fn list_paragraph(&mut self, event: &Event<'_>) {
        // A lazy continuation can still meet the grammar's indentation
        // threshold even if it falls short of the list marker width.
        self.runs.fields(|rows| {
            for line in event.surface_lines() {
                let mut start = line.raw_content().start.max(event.span.start);
                let end = line.ending().start.min(event.span.end);
                if line.lazy && start < end {
                    start = list_indent_end(self.source.as_bytes(), start, end);
                }
                rows.push(start..end, PARAGRAPH);
            }
        });
    }

    fn task(&mut self, span: Span) {
        self.runs.enter(span, &["meta.link.reference.markdown"]);
        self.runs.fields(|fields| {
            fields.push(
                span.start..span.start + 1,
                &["punctuation.definition.link.title.begin.markdown"],
            );
            fields.push(span.start + 1..span.end - 1, LINK_TITLE);
            fields.push(
                span.end - 1..span.end,
                &["punctuation.definition.link.title.end.markdown"],
            );
        });
    }

    fn block(&mut self, event: &Event<'_>, context: Option<Context<'_>>, scopes: Scopes) {
        if context.is_none() {
            self.runs.enter(event.span, scopes);
            return;
        }
        self.runs.fields(|rows| {
            for range in block_line_ranges(event.surface_lines(), event.span, context) {
                rows.push(range, scopes);
            }
        });
    }

    fn heading(
        &mut self,
        event: &Event<'_>,
        parts: &[SyntaxPart],
        level: u8,
        setext: bool,
        context: Option<Context<'_>>,
    ) {
        if setext {
            self.fragments(event, PARAGRAPH);
            for part in parts.iter().filter(|part| part.role == SyntaxRole::Marker) {
                self.runs.enter(
                    part.span,
                    if level == 1 {
                        &["markup.heading.setext.1.markdown"]
                    } else {
                        &["markup.heading.setext.2.markdown"]
                    },
                );
            }
            return;
        }
        let mut markers = parts.iter().filter(|part| part.role == SyntaxRole::Marker);
        let Some(opening) = markers.next() else {
            return;
        };
        let closing = markers.next();
        self.block(event, context, HEADING);
        let level_scope: Scopes = match level {
            1 => &["heading.1.markdown"],
            2 => &["heading.2.markdown"],
            3 => &["heading.3.markdown"],
            4 => &["heading.4.markdown"],
            5 => &["heading.5.markdown"],
            _ => &["heading.6.markdown"],
        };
        self.runs
            .enter(opening.span.start..event.span.end, level_scope);
        let end = closing.map_or(event.span.end, |part| part.span.start);
        let content = trim(self.source, opening.span.end..end);
        let marker: Scopes = &["punctuation.definition.heading.markdown"];
        self.runs.fields(|fields| {
            fields.push(opening.span, marker);
            fields.fragments(event, content, SECTION);
            if let Some(closing) = closing {
                fields.push(closing.span, marker);
            }
        });
    }

    fn fence(&mut self, parts: &[SyntaxPart]) {
        for part in parts {
            match part.role {
                SyntaxRole::Marker => self
                    .runs
                    .emit(part.span, &["punctuation.definition.markdown"]),
                SyntaxRole::Info => {
                    let info = span_text(self.source, part.span);
                    if let Some(len) = fence_language_len(info) {
                        let end = part.span.start + len as u32;
                        self.runs.emit(
                            part.span.start..end,
                            &["fenced_code.block.language.markdown"],
                        );
                        self.runs.emit(
                            end..part.span.end,
                            &["fenced_code.block.language.attributes.markdown"],
                        );
                    } else {
                        self.runs.emit(part.span, &["fenced_code.block.language"]);
                    }
                }
                _ => {}
            }
        }
    }

    fn is_table(&self, event: &Event<'_>) -> bool {
        self.source.as_bytes().get(event.span.start as usize) == Some(&b'|')
    }

    fn table(
        &mut self,
        event: &Event<'_>,
        parts: &[SyntaxPart],
        context: Option<Context<'_>>,
        in_table: bool,
    ) {
        if !in_table {
            self.block(event, context, PARAGRAPH);
            return;
        }
        self.block(event, context, &["markup.table.markdown"]);
        let source = self.source.as_bytes();
        self.runs.fields(|row| {
            for part in parts {
                if part.role == SyntaxRole::Separator {
                    table_separator(row, source, part.span);
                }
            }
        });
    }

    fn code_span(&mut self, event: &Event<'_>, parts: &[SyntaxPart]) {
        let raw: Scopes = &["markup.inline.raw.string.markdown"];
        let punctuation: Scopes = &["punctuation.definition.raw.markdown"];
        if let [open, close] = parts
            && self
                .runs
                .try_delimited(open.span, close.span, raw, punctuation)
        {
            return;
        }
        self.delimited(event, parts, raw, punctuation);
    }

    fn delimited(
        &mut self,
        event: &Event<'_>,
        parts: &[SyntaxPart],
        content: Scopes,
        marker: Scopes,
    ) {
        self.fragments(event, content);
        self.runs.fields(|fields| {
            for part in parts {
                if part.role == SyntaxRole::Marker {
                    fields.push(part.span, marker);
                }
            }
        });
    }

    fn literal_punctuation(&mut self, event: &Event<'_>) {
        let source = self.source.as_bytes();
        if memchr::memchr2(b'<', b'&', span_text(self.source, event.span).as_bytes()).is_none() {
            return;
        }
        for fragment in event.fragments() {
            let bytes = span_text(self.source, fragment).as_bytes();
            for offset in memchr::memchr2_iter(b'<', b'&', bytes) {
                let start = fragment.start + offset as u32;
                if source[start as usize] == b'<' {
                    if source.get((start + 1) as usize).is_none_or(|byte| {
                        !byte.is_ascii_alphabetic() && !matches!(*byte, b'/' | b'?' | b'$' | b'!')
                    }) {
                        self.runs
                            .emit(start..start + 1, &["meta.other.valid-bracket.markdown"]);
                    }
                    continue;
                }
                let mut end = start + 1;
                while end < fragment.end && source[end as usize].is_ascii_alphanumeric() {
                    end += 1;
                }
                let invalid_name =
                    end > start + 1 && end < fragment.end && source[end as usize] == b';';
                self.runs.emit(
                    start..start + 1,
                    if invalid_name {
                        &["invalid.illegal.ambiguous-ampersand.html"]
                    } else {
                        &["meta.other.valid-ampersand.markdown"]
                    },
                );
            }
        }
    }

    fn escape(&mut self, event: &Event<'_>) {
        let span = event.span;
        let escaped = self.source.as_bytes().get((span.start + 1) as usize);
        if escaped.is_some_and(|byte| b"-`*_#+.!(){}[]\\>".contains(byte)) {
            self.runs
                .emit(span, &["constant.character.escape.markdown"]);
        }
    }

    fn link(&mut self, event: &Event<'_>, parts: &[SyntaxPart], image: bool, reference: bool) {
        let scope: Scopes = match (image, reference) {
            (false, false) => &["meta.link.inline.markdown"],
            (true, false) => &["meta.image.inline.markdown"],
            (false, true) => &["meta.link.reference.markdown"],
            (true, true) => &["meta.image.reference.markdown"],
        };
        self.fragments(event, scope);
        let mut markers = parts.iter().filter(|part| part.role == SyntaxRole::Marker);
        let Some(first) = markers.next() else { return };
        let open = if image {
            let Some(bracket) = markers.next() else {
                return;
            };
            Span::from(first.span.start..bracket.span.end)
        } else {
            first.span
        };
        let Some(close) = markers.next() else { return };
        let title = title_bounds(parts);
        let source = self.source;
        self.runs.fields(|fields| {
            fields.push(
                open,
                if image {
                    &["punctuation.definition.link.description.begin.markdown"]
                } else {
                    &["punctuation.definition.link.title.begin.markdown"]
                },
            );
            for part in parts {
                if part.span.start < open.end {
                    continue;
                }
                match part.role {
                    SyntaxRole::Label => fields.fragments(
                        event,
                        part.span,
                        if image { IMAGE_TITLE } else { LINK_TITLE },
                    ),
                    SyntaxRole::Destination => {
                        fields.fragments(event, part.span, if image { IMAGE_URL } else { URL })
                    }
                    SyntaxRole::Reference if part.span.start >= close.span.end => {
                        fields.fragments(event, part.span, REFERENCE)
                    }
                    SyntaxRole::Title => fields.fragments(event, part.span, TITLE),
                    SyntaxRole::Marker if part.span == close.span => fields.push(
                        part.span,
                        if image {
                            &["punctuation.definition.link.description.end.markdown"]
                        } else {
                            &["punctuation.definition.link.title.end.markdown"]
                        },
                    ),
                    SyntaxRole::Marker => {
                        fields.push(part.span, link_marker(source, part.span, title, image))
                    }
                    _ => {}
                }
            }
        });
    }

    fn autolink(&mut self, event: &Event<'_>, text: &str) {
        let email = text.contains('@') && !text.contains("://");
        let inet = ["<http://", "<https://", "<ftp://"]
            .iter()
            .any(|prefix| text.starts_with(prefix));
        if !email && !inet {
            return;
        }
        self.fragments(
            event,
            if email {
                &["meta.link.email.lt-gt.markdown"]
            } else {
                &["meta.link.inet.markdown"]
            },
        );
        let span = event.span;
        self.runs.emit(
            span.start..span.start + 1,
            &["punctuation.definition.link.markdown"],
        );
        self.runs.emit(span.start + 1..span.end - 1, URL);
        if !email {
            self.runs.emit(
                span.end - 1..span.end,
                &["punctuation.definition.link.markdown"],
            );
        }
    }

    fn footnote(&mut self, event: &Event<'_>) {
        let span = event.span;
        self.fragments(event, &["meta.link.reference.markdown"]);
        self.runs.emit(
            span.start..span.start + 1,
            &["punctuation.definition.link.title.begin.markdown"],
        );
        self.runs.emit(span.start + 1..span.end - 1, LINK_TITLE);
        self.runs.emit(
            span.end - 1..span.end,
            &["punctuation.definition.link.title.end.markdown"],
        );
    }

    fn link_definition(&mut self, event: &Event<'_>, parts: &[SyntaxPart]) {
        self.fragments(event, &["meta.link.reference.def.markdown"]);
        let title = title_bounds(parts);
        let source = self.source;
        self.runs.fields(|fields| {
            for part in parts {
                match part.role {
                    SyntaxRole::Label => fields.fragments(event, part.span, REFERENCE),
                    SyntaxRole::Separator => {
                        fields.push(part.span, &["punctuation.separator.key-value.markdown"])
                    }
                    SyntaxRole::Destination => fields.fragments(event, part.span, URL),
                    SyntaxRole::Title => fields.fragments(event, part.span, TITLE),
                    SyntaxRole::Marker => {
                        fields.push(part.span, link_marker(source, part.span, title, true))
                    }
                    _ => {}
                }
            }
        });
    }

    fn entity(&mut self, event: &Event<'_>) {
        let span = event.span;
        let text = span_text(self.source, span);
        let scope: Scopes = if text.starts_with("&#x") || text.starts_with("&#X") {
            &["constant.character.entity.numeric.hexadecimal.html"]
        } else if text.starts_with("&#") {
            &["constant.character.entity.numeric.decimal.html"]
        } else {
            match text {
                "&amp;" => &["constant.character.entity.named.amp.html"],
                "&lt;" => &["constant.character.entity.named.lt.html"],
                "&gt;" => &["constant.character.entity.named.gt.html"],
                "&quot;" => &["constant.character.entity.named.quot.html"],
                "&apos;" => &["constant.character.entity.named.apos.html"],
                "&copy;" => &["constant.character.entity.named.copy.html"],
                "&nbsp;" => &["constant.character.entity.named.nbsp.html"],
                _ => &["constant.character.entity.named.html"],
            }
        };
        self.fragments(event, scope);
        self.runs.emit(
            span.start..span.start + 1,
            &["punctuation.definition.entity.html"],
        );
        if !text.starts_with("&#") {
            self.runs.emit(
                span.end - 1..span.end,
                &["punctuation.definition.entity.html"],
            );
        }
    }

    fn html_comment(&mut self, event: &Event<'_>) {
        let span = event.span;
        let text = span_text(self.source, span).trim_end_matches(['\r', '\n']);
        let Some(body) = text.strip_prefix("<!--") else {
            return;
        };
        self.fragments(event, &["comment.block.html"]);
        self.runs.enter(
            span.start..span.start + 4,
            &["punctuation.definition.comment.html"],
        );
        if body.ends_with("-->") {
            let end = span.start + text.len() as u32;
            self.runs
                .enter(end - 3..end, &["punctuation.definition.comment.html"]);
        }
    }

    fn math(&mut self, event: &Event<'_>, parts: &[SyntaxPart], block: bool) {
        let mut markers = parts.iter().filter(|part| part.role == SyntaxRole::Marker);
        let Some(open) = markers.next() else { return };
        let Some(close) = markers.next() else { return };
        self.fragments(
            event,
            if block {
                &["markup.math.block.markdown"]
            } else {
                &["markup.math.inline.markdown"]
            },
        );
        self.runs
            .emit(open.span, &["punctuation.definition.math.begin.markdown"]);
        for fragment in event.fragments() {
            let start = fragment.start.max(open.span.end);
            let end = fragment.end.min(close.span.start);
            if start >= end {
                continue;
            }
            let mut cursor = start;
            for at in start..end {
                if matches!(
                    self.source.as_bytes()[at as usize],
                    b'+' | b'*' | b'/' | b'_' | b'^' | b'-'
                ) {
                    self.runs.emit(cursor..at, &["meta.embedded.math.markdown"]);
                    self.runs.emit(
                        at..at + 1,
                        &[
                            "meta.embedded.math.markdown",
                            "punctuation.math.operator.latex",
                        ],
                    );
                    cursor = at + 1;
                }
            }
            self.runs
                .emit(cursor..end, &["meta.embedded.math.markdown"]);
        }
        self.runs
            .emit(close.span, &["punctuation.definition.math.end.markdown"]);
    }
}

// The Markdown grammar separates attributes only for its built-in languages.
// This is independent of the guest highlighters registered by the caller.
fn fence_language_len(info: &str) -> Option<usize> {
    #[rustfmt::skip]
    const ALIASES: &[&str] = &[
        ".textmate_init", "abap", "appraisals", "aw", "bash", "bash_login", "bash_logout",
        "bash_profile", "bashrc", "bat", "batch", "berksfile", "berksfile.lock", "bibtex", "bsh",
        "c", "c#", "c++", "cakefile", "capfile", "cgi", "cheffile", "cjs", "clj", "cljs",
        "clojure", "coffee", "coffee.erb", "commit_editmsg", "conf", "cpp", "cpt", "cpy",
        "cs", "csharp", "css", "css.erb", "ctp", "cxx", "dart", "dataviewjs", "ddl", "diff",
        "dml", "dockerfile", "dtml", "elixir", "erlang", "es6", "f#", "fcgi", "fs", "fsharp",
        "gemfile", "gemspec", "git-rebase-todo", "gitignore", "gnumakefile", "go", "golang",
        "groovy", "guardfile", "gvy", "gyp", "gypi", "h", "handlebars", "hbs", "hobofile",
        "htm", "html", "ignore", "inc", "ini", "irbrc", "jade", "java", "javascript", "js",
        "json", "json5", "jsonc", "jsonl", "jsonlines", "jsp", "jsx", "julia", "latex", "less",
        "log", "lua", "m", "makefile", "markdown", "md", "merge_msg", "mjs", "mm", "nqp",
        "obj-c", "objc", "objective-c", "objectivec", "ocamlmakefile", "opml", "p6", "patch",
        "perl", "perl6", "php", "php3", "php4", "php5", "phpt", "phtml", "pl", "pl6", "pm",
        "pm6", "pod", "powershell", "prawn", "profile", "ps1", "psd1", "psgi", "psm1", "pt",
        "pug", "puppetfile", "pwsh", "py", "py3", "python", "pyw", "r", "rake", "rakefile",
        "rantfile", "rb", "rbx", "re", "regexp", "rej", "restructuredtext", "rjs", "rprofile",
        "rpy", "rs", "rss", "rst", "ru", "ruby", "rust", "s", "sbt", "scala", "sconscript",
        "sconstruct", "scss", "sh", "shell", "shtml", "sql", "sublime-build", "sublime-completions",
        "sublime-keymap", "sublime-menu", "sublime-mousemap", "sublime-project", "sublime-settings",
        "sublime-theme", "swift", "t", "tex", "thorfile", "tld", "tmpl", "tpl", "ts", "tsx",
        "twig", "typescript", "vagrantfile", "vb", "vcl", "xhtml", "xml", "xsd", "xsl", "xslt",
        "yaml", "yang", "yml", "zsh",
    ];
    let end = info
        .find([' ', '\t', ':', ',', '{', '?'])
        .unwrap_or(info.len());
    let tag = &info.as_bytes()[..end];
    ALIASES
        .binary_search_by(|name| name.bytes().cmp(tag.iter().map(u8::to_ascii_lowercase)))
        .ok()
        .map(|_| end)
}

fn block_line_ranges<'a>(
    lines: &'a [SourceLine],
    span: Span,
    context: Option<Context<'a>>,
) -> impl Iterator<Item = Range<u32>> {
    let parent_lines = context.map(|context| context.lines);
    lines
        .iter()
        .take_while(move |line| !span.is_empty() && line.raw.start < span.end)
        .map(move |line| {
            let end = span.end.min(line.raw.end);
            let start = prefix_start(parent_lines, line.raw.start);
            span.start.max(start).min(end)..end
        })
}

fn prefix_start(lines: Option<&[SourceLine]>, physical_start: u32) -> u32 {
    let Some(lines) = lines else {
        return physical_start;
    };
    lines
        .binary_search_by_key(&physical_start, |line| line.raw.start)
        .map_or(physical_start, |index| lines[index].prefix().end)
}

fn list_indent_end(source: &[u8], start: u32, end: u32) -> u32 {
    if source.get(start as usize) == Some(&b'\t') {
        return start + 1;
    }
    let spaces = source[start as usize..end as usize]
        .iter()
        .take_while(|&&byte| byte == b' ')
        .take(4)
        .count();
    if spaces >= 2 {
        start + spaces as u32
    } else {
        start
    }
}

fn table_separator(row: &mut runs::Fields, source: &[u8], span: Span) {
    let mut cursor = span.start;
    while cursor < span.end {
        match source[cursor as usize] {
            b'|' => {
                row.push(
                    cursor..cursor + 1,
                    &["punctuation.definition.table.markdown"],
                );
                cursor += 1;
            }
            b'-' | b':' => {
                let begin = cursor;
                cursor += 1;
                while cursor < span.end && matches!(source[cursor as usize], b'-' | b':') {
                    cursor += 1;
                }
                row.push(begin..cursor, &["punctuation.separator.table.markdown"]);
            }
            _ => cursor += 1,
        }
    }
}

fn link_marker(source: &str, span: Span, title: Option<(u32, u32)>, constant: bool) -> Scopes {
    if title.is_some_and(|(start, _)| start == span.end) {
        return &[
            "string.other.link.description.title.markdown",
            "punctuation.definition.string.begin.markdown",
        ];
    }
    if title.is_some_and(|(_, end)| end == span.start) {
        return &[
            "string.other.link.description.title.markdown",
            "punctuation.definition.string.end.markdown",
        ];
    }
    match source.as_bytes()[span.start as usize] {
        b'(' | b')' => &["punctuation.definition.metadata.markdown"],
        b'<' | b'>' => &["punctuation.definition.link.markdown"],
        b'[' | b']' if constant => &["punctuation.definition.constant.markdown"],
        b'[' => &["punctuation.definition.constant.begin.markdown"],
        b']' => &["punctuation.definition.constant.end.markdown"],
        _ => &[],
    }
}

fn title_bounds(parts: &[SyntaxPart]) -> Option<(u32, u32)> {
    let mut spans = parts.iter().filter(|part| part.role == SyntaxRole::Title);
    let first = spans.next()?.span;
    let last = spans.next_back().map_or(first, |part| part.span);
    Some((first.start, last.end))
}
