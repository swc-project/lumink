//! Track indentation alongside open collections so incomplete mappings
//! retain their enclosing TextMate scopes.

use super::{
    Builder, Context, Scopes, indices, line_breaks, scopes,
    tag::{self, Directive, ReservedWord, Version},
};
use crate::{
    parser::{BlockBody, BlockIndent, CollectionStyle, Scalar, ScalarStyle},
    token::skip_trivia,
};
use lumink_core::ByteRange;

#[derive(Clone, Copy)]
pub(super) enum SyntaxEvent {
    Directive,
    DocumentStart,
    DocumentEnd,
    StreamEnd,
    CollectionStart {
        mapping: bool,
        style: CollectionStyle,
    },
    CollectionEnd,
    MappingKey,
    MappingValue,
    BlockHeader,
    Scalar(Scalar),
    BlockBody(BlockBody),
    FlowEntry,
    Comment,
    KeyProperty,
}

struct Layer {
    range: ByteRange,
    scopes: Scopes,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ExplicitKey {
    Pending,
    Plain,
    Closed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct BlockContext {
    mapping: bool,
    in_key: bool,
    in_value: bool,
}

struct IndentColumn {
    context: BlockContext,
    key: usize,
}

struct Frame {
    layer: usize,
    value: Option<usize>,
    value_content_start: Option<u32>,
    pair: Option<usize>,
    explicit_key: Option<(usize, ExplicitKey)>,
    explicit_block_value: bool,
    flow: bool,
    mapping: bool,
    column: u32,
}

#[derive(Default)]
pub(super) struct Structure {
    layers: Vec<Layer>,
    frames: Vec<Frame>,
    document: Option<usize>,
    block_scalar: Option<usize>,
    version: Option<(Version, usize)>,
    directives: Option<usize>,
    reserved_word: Option<ReservedWord>,
    line_start: u32,
    trailing_trivia: Option<ByteRange>,
    pending_indent: Option<usize>,
    pending_mapping: Option<usize>, // Frame index of a delayed block mapping.
    sequence_margin: u32,
    builder: Builder,
    indent_columns: Vec<IndentColumn>,
    indent_stack: Vec<&'static str>,
    is_key: bool,
}

impl Structure {
    pub(super) fn new(line_start: u32) -> Self {
        Self {
            line_start,
            ..Self::default()
        }
    }

    pub(super) fn context(&self) -> Context {
        Context {
            has_escapes: false,
            multiline: false,
            reserved_word: self.reserved_word,
            flow: self.frames.last().is_some_and(|frame| frame.flow),
            mapping: self.frames.last().is_some_and(|frame| frame.mapping),
            version: self.version.map(|(version, _)| version),
            is_key: self.is_key,
        }
    }

    fn layer(&mut self, start: u32, end: u32, scopes: Scopes) -> usize {
        let id = self.layers.len();
        self.layers.push(Layer {
            range: ByteRange { start, end },
            scopes,
        });
        id
    }

    fn open(&mut self, start: u32, scopes: Scopes) -> usize {
        self.layer(start, start, scopes)
    }

    fn close(&mut self, id: usize, end: u32) {
        let range = &mut self.layers[id].range;
        range.end = end.max(range.start);
    }

    pub(super) fn misplaced_entry(&mut self, source: &str, range: ByteRange) -> bool {
        self.sequence_margin = 0;
        let column = range.start.saturating_sub(self.line_start);
        if self
            .frames
            .last()
            .is_none_or(|frame| column >= frame.column)
        {
            return false;
        }
        self.settle_indent(source, range.start, false);
        self.layer(
            range.start,
            range.end,
            scopes!("invalid.illegal.expected-indentation.yaml"),
        );
        true
    }

    // The parser can merge subsequent, correctly aligned items into the
    // same scalar. Hand their values back to the normal token projection.
    #[cold]
    pub(super) fn continuation(
        &mut self,
        source: &str,
        start: u32,
        end: u32,
        mut emit: impl FnMut(ByteRange, Context),
    ) {
        let text = &source[start as usize..end as usize];
        let column = self.frames.last().expect("open sequence").column;
        let mut at = start;
        for offset in line_breaks(text).chain([text.len()]) {
            let stop = start + offset as u32;
            if at != start {
                self.line_start = at;
                at = self.line_prefix(source, at, stop);
            }
            let line = &source[at as usize..stop as usize];
            if at - self.line_start == column
                && matches!(line.as_bytes(), [b'-'] | [b'-', b' ' | b'\t', ..])
            {
                self.layer(
                    at,
                    at + 1,
                    scopes!("punctuation.definition.block.sequence.item.yaml"),
                );
                let value = line[1..].trim_start_matches([' ', '\t']);
                let begin = stop - value.len() as u32;
                self.whitespace(source, at + 1, begin);
                if begin < stop {
                    emit((begin..stop).into(), self.context());
                }
            } else if at < stop {
                self.plain_line(line, at, stop);
            }
            at = stop.saturating_add(1);
        }
    }

    fn plain_line(&mut self, line: &str, at: u32, stop: u32) {
        self.layer(at, stop, scopes!("string.unquoted.plain.out.yaml"));
        let content = line.trim_start_matches([' ', '\t']);
        self.layer(
            at,
            stop - content.len() as u32,
            scopes!("punctuation.whitespace.separator.yaml"),
        );
        for (i, _) in line.match_indices(':') {
            if line[i + 1..].starts_with([' ', '\t']) || i + 1 == line.len() {
                let colon = at + i as u32;
                self.layer(
                    colon,
                    colon + 1,
                    scopes!("invalid.illegal.multiline-key.yaml"),
                );
            }
        }
    }

    // Properties at the block mapping's column can be emitted before the
    // parser identifies the key. Keep that prefix available to the writer
    // until the node arrives and confirms the entry boundary.
    fn entry_start(&self, source: &str, at: u32) -> u32 {
        let Some(frame) = self.frames.last() else {
            return at;
        };
        if frame.flow || !frame.mapping {
            return at;
        }
        let previous = frame.value.or(frame.explicit_key.map(|(key, _)| key));
        let prefix = self.line_start + frame.column;
        if prefix < at
            && matches!(source.as_bytes().get(prefix as usize), Some(b'&' | b'!'))
            && previous.is_some_and(|id| self.layers[id].range.start < self.line_start)
            && source.as_bytes()[indices((self.line_start..prefix).into())]
                .iter()
                .all(|&b| b == b' ')
        {
            return prefix;
        }
        at
    }

    fn end_pair(&mut self, end: u32) {
        if let Some(frame) = self.frames.last_mut() {
            let value = frame.value.take();
            let pair = frame.pair.take();
            let explicit = frame.explicit_key.take();
            if let Some(id) = value {
                self.close(id, end);
            }
            if let Some(id) = pair {
                self.close(id, end);
            }
            if let Some((id, _)) = explicit {
                self.close(id, end);
            }
        }
    }

    fn block_body(&mut self, source: &str, start: u32, end: u32, body: BlockBody) {
        let Some(id) = self.block_scalar.take() else {
            return;
        };
        if start == end {
            self.close(id, end);
            return;
        }
        let explicit = body.indent_kind == BlockIndent::Explicit;
        let mut content_indent = body.content_indent;
        let mut first_content = true;
        let mut leading_indent = 0;
        let mut offset = start;
        // The parser owns content and its indentation. The editor scopes
        // indentation separately from the actual scalar text on each line.
        for part in source[indices(ByteRange { start, end })].split_inclusive(['\r', '\n']) {
            let line = part.trim_end_matches(['\r', '\n']);
            let line_end = offset + line.len() as u32;
            let text = line.trim_start_matches(' ');
            let spaces = (line.len() - text.len()) as u32;
            if first_content && !explicit {
                // Initial empty lines establish a lower bound on the
                // indentation of the first non-empty line.
                leading_indent = leading_indent.max(spaces);
                content_indent = content_indent.max(leading_indent);
            }
            let underindented = spaces < leading_indent;
            let indent = spaces.min(content_indent);
            let indent_end = offset + indent;
            let scalar_start = self.write_block_columns(offset, indent, 0);
            if scalar_start < indent_end {
                let scopes: Scopes = if explicit || (first_content && !underindented) {
                    scopes!("punctuation.whitespace.indentation.yaml")
                } else {
                    scopes!(
                        "string.unquoted.block.yaml",
                        "punctuation.whitespace.indentation.yaml"
                    )
                };
                self.layer(scalar_start, indent_end, scopes);
            }
            if indent_end < line_end {
                self.layer(indent_end, line_end, scopes!("string.unquoted.block.yaml"));
                if underindented && let Some(first) = text.chars().next() {
                    self.layer(
                        indent_end,
                        indent_end + first.len_utf8() as u32,
                        scopes!("invalid.illegal.expected-indentation.yaml"),
                    );
                }
                first_content = false;
            }
            offset += part.len() as u32;
        }
        if source.as_bytes()[indices(ByteRange { start, end })]
            .last()
            .is_some_and(|b| matches!(b, b'\r' | b'\n'))
        {
            self.line_start = end;
        }
        let stop = if explicit {
            end
        } else {
            self.block_scope_end(source, end)
        };
        self.close(id, stop);

        // With inferred indentation, the scalar scope extends through
        // trailing comments. Delay the mapping until that scope ends.
        if stop > end
            && let Some(index) = self.pending_mapping_frame()
        {
            let layer = self.frames[index].layer;
            self.layers[layer].range = (stop..stop).into();
        }
    }

    #[inline]
    fn whitespace(&mut self, source: &str, start: u32, end: u32) {
        let parent = self.frames.last();
        if start != self.line_start {
            self.layer(start, end, scopes!("punctuation.whitespace.separator.yaml"));
            return;
        }
        if parent.is_some_and(|frame| frame.flow) {
            // A flow collection does not consume the enclosing block's
            // indentation columns on a continuation line.
            let cursor = self.line_prefix(source, start, end);
            self.layer(
                cursor,
                end,
                scopes!("punctuation.whitespace.separator.yaml"),
            );
            return;
        }

        // Block columns are resolved when the first token arrives. Only
        // the part beyond those columns keeps the provisional scope.
        let before_node = parent.is_none_or(|frame| {
            end - start > frame.column
                && (!frame.mapping || frame.value.is_some() || frame.explicit_key.is_some())
        });
        let scopes: Scopes = if before_node && self.block_scalar.is_none() {
            scopes!("punctuation.whitespace.separator.yaml")
        } else {
            scopes!("punctuation.whitespace.indentation.yaml")
        };
        self.pending_indent = Some(self.layer(start, end, scopes));

        // A blank or comment-only line cannot open a child collection.
        if matches!(
            source.as_bytes().get(end as usize),
            None | Some(b'\r' | b'\n' | b'#')
        ) {
            self.settle_indent(source, end, true);
        }
    }

    fn settle_indent(&mut self, source: &str, end: u32, value_prefix: bool) {
        if self.frames.is_empty() {
            self.settle_document_prefix(end);
            return;
        }
        let Some(layer) = self.pending_indent.take() else {
            return;
        };
        if self.layers[layer].range.end != end
            || self.document.is_none()
            || self.block_scalar.is_some()
            || self.frames.last().is_some_and(|frame| frame.flow)
        {
            return;
        }
        let start = self.layers[layer].range.start;
        let mut cursor = self.line_prefix(source, start, end);
        if value_prefix && cursor < end {
            let index = self.frames.len() - 1;
            if let Some(value) = self.frames[index].value {
                let value_start = self.layers[value].range.start;
                // Comments before the first value token inherit its separator
                // scope. Cache the end so physical lines never rescan the gap.
                if value_start < start && source.as_bytes()[value_start as usize] == b':' {
                    let content_start =
                        *self.frames[index]
                            .value_content_start
                            .get_or_insert_with(|| {
                                skip_trivia(source.as_bytes(), value_start as usize + 1) as u32
                            });
                    if end <= content_start {
                        self.build_parent_stack(index);
                        append_scopes(
                            &mut self.indent_stack,
                            self.layers[self.frames[index].layer].scopes,
                        );
                        append_scopes(&mut self.indent_stack, self.layers[value].scopes);
                        self.indent_stack
                            .push("punctuation.whitespace.separator.yaml");
                        self.builder
                            .push_run(ByteRange { start: cursor, end }, &self.indent_stack);
                        cursor = end;
                    }
                }
            }
        }
        // The prefix already has a complete indentation stack.
        self.layers[layer].range.start = cursor;
    }

    fn line_prefix(&mut self, source: &str, start: u32, end: u32) -> u32 {
        // Tabs are separators, never indentation columns.
        let width = source.as_bytes()[indices(ByteRange { start, end })]
            .iter()
            .take_while(|&&b| b == b' ')
            .count();
        self.write_block_columns(start, width as u32, 0)
    }

    // At each depth, keep the first layer ID that produced this block prefix.
    // Siblings can share it across lines and columns. A different prefix
    // invalidates every deeper entry, even if the next child looks the same.
    fn remember_indent(&mut self, layer: usize, mapping: bool) {
        let Some(parent) = self.frames.last() else {
            // The version is fixed for the document. A new root starts a
            // fresh set of columns even if the block structure is identical.
            self.indent_columns.clear();
            return;
        };
        let depth = self.frames.len() - 1;
        // The parser only opens blocks outside flow collections. The last
        // frame therefore suffices to tell whether a prefix is in flow.
        debug_assert!(!parent.flow);
        let context = BlockContext {
            mapping,
            in_key: parent.explicit_key.is_some(),
            in_value: parent.value.is_some(),
        };
        if let Some(column) = self.indent_columns.get(depth)
            && column.context == context
        {
            return;
        }
        self.indent_columns.truncate(depth);
        self.indent_columns.push(IndentColumn {
            context,
            key: layer,
        });
    }

    // A block scalar's physical lines and ordinary line prefixes share
    // the same enclosing columns. A compact collection starts at its own
    // column after the indicator. Return the first byte owned by the node.
    fn write_block_columns(&mut self, start: u32, width: u32, first: usize) -> u32 {
        let mut cursor = start;
        for (index, frame) in self.frames.iter().enumerate().skip(first) {
            if cursor == start + width || frame.flow {
                break;
            }
            let boundary = start + frame.column.min(width);
            if boundary <= cursor {
                continue;
            }
            let stack = &mut self.indent_stack;
            let key = if index == 0 {
                frame.layer
            } else {
                self.indent_columns[index - 1].key
            };
            self.builder
                .push_run_in_context((cursor..boundary).into(), index, key, || {
                    parent_stack(stack, self.version, &self.frames[..index], &self.layers);
                    append_scopes(stack, self.layers[frame.layer].scopes);
                    stack.push("punctuation.whitespace.indentation.yaml");
                    stack
                });
            cursor = boundary;
        }
        cursor
    }

    fn compact_block_prefix(&self, source: &str, start: u32, mapping: bool) -> Option<u32> {
        let gap = self.layers.last()?;
        let gap_start = gap.range.start;
        let marker = gap_start.checked_sub(1)?;
        let parent = self.frames.last()?;
        if self.document.is_none()
            || self.block_scalar.is_some()
            || marker < self.line_start
            || gap_start >= start
            || gap.range.end != start
            || gap.scopes != scopes!("punctuation.whitespace.separator.yaml")
            || parent.flow
            || !source.as_bytes()[indices((gap_start..start).into())]
                .iter()
                .all(|&b| b == b' ')
        {
            return None;
        }
        let starts_block = mapping || source.as_bytes().get(start as usize) == Some(&b'-');
        let valid = match source.as_bytes()[marker as usize] {
            b'-' => {
                !parent.mapping && !self.frames.iter().any(|frame| frame.explicit_key.is_some())
            }
            b'?' if starts_block && parent.mapping => parent
                .explicit_key
                .is_some_and(|(key, _)| self.layers[key].range.start == marker),
            b':' if starts_block && parent.explicit_block_value => parent
                .value
                .is_some_and(|value| self.layers[value].range.start == marker),
            _ => false,
        };
        valid.then_some(gap_start)
    }

    fn settle_document_prefix(&mut self, end: u32) {
        let Some(id) = self.pending_indent.take() else {
            return;
        };
        let Some(document) = self.document else {
            return;
        };
        let document_start = self.layers[document].range.start;
        let prefix = &mut self.layers[id].range;
        if prefix.end != end || prefix.start >= document_start {
            return;
        }
        // The editor starts the document before the separator. The parser
        // can start it at the first scalar or flow delimiter instead.
        let range = *prefix;
        prefix.start = prefix.end;
        self.build_parent_stack(0);
        self.indent_stack
            .push("punctuation.whitespace.separator.yaml");
        self.builder.push_run(range, &self.indent_stack);
    }

    fn build_parent_stack(&mut self, index: usize) {
        parent_stack(
            &mut self.indent_stack,
            self.version,
            &self.frames[..index],
            &self.layers,
        );
    }

    // The grammar's implicit-key lookahead requires content between flow
    // delimiters. An empty first key leaves a standalone flow collection
    // followed by unrecognized text until the next physical line.
    fn empty_flow_key(&mut self, source: &str, start: u32) -> Option<u32> {
        let tail = source.get(start as usize..)?;
        let rest = tail
            .strip_prefix("[]")
            .or_else(|| tail.strip_prefix("{}"))?;
        let rest = rest.trim_start_matches([' ', '\t']);
        if !rest.starts_with(':') {
            return None;
        }
        self.settle_indent(source, start, true);
        self.build_parent_stack(self.frames.len());
        self.indent_stack.push("invalid.illegal.unrecognized.yaml");
        let mut at = source.len() - rest.len();
        let end = at + rest.find(['\r', '\n']).unwrap_or(rest.len());
        while at < end && source.as_bytes()[at] != b'#' {
            let stop = at + source[at..end].find([' ', '\t']).unwrap_or(end - at);
            self.builder
                .push_run((at as u32..stop as u32).into(), &self.indent_stack);
            at = end - source[stop..end].trim_start_matches([' ', '\t']).len();
        }
        Some(end as u32)
    }

    fn pending_mapping_frame(&self) -> Option<usize> {
        self.pending_mapping
            .filter(|&index| self.frames.len() == index + 1)
    }

    // An empty first key still opens a parser frame, but its first line is
    // outside the TextMate mapping. Keep the original layer empty and open
    // the real one only after the line and any multiline value have ended.
    fn before_mapping(&mut self, start: u32) -> bool {
        let Some(index) = self.pending_mapping_frame() else {
            return false;
        };
        if self.block_scalar.is_some() {
            return false;
        }
        let pending = &self.layers[self.frames[index].layer];
        if start < pending.range.start {
            return true;
        }
        self.frames[index].layer = self.open(start, pending.scopes);
        self.pending_mapping = None;
        false
    }

    fn close_directives(&mut self, at: u32) {
        if let Some(id) = self.directives.take() {
            self.close(id, at);
        }
        self.reserved_word = None;
    }

    fn directive(&mut self, token: &str, start: u32) {
        self.close_directives(start);
        let kind = tag::classify(token);
        let nested = self.version.is_some() && !matches!(kind, Directive::Version(_));
        match kind {
            Directive::Version(version) => {
                if let Some((_, id)) = self.version.take() {
                    self.close(id, start);
                }
                self.version = Some((version, self.open(start, version.scopes())));
            }
            Directive::Reserved(name_end) => {
                self.reserved_word = Some(if token[name_end..].trim().is_empty() {
                    ReservedWord::Name
                } else {
                    ReservedWord::Parameter
                });
            }
            Directive::Tag => {}
        }
        let scopes: Scopes = if nested {
            scopes!("meta.directives.yaml", "meta.directives.yaml")
        } else {
            scopes!("meta.directives.yaml")
        };
        self.directives = Some(self.open(start, scopes));
    }

    // Uncovered whitespace has no token; consume it before applying the next
    // parser event so ownership remains with the currently open scopes.
    pub(super) fn gap(&mut self, source: &str, mut cursor: u32, end: u32) {
        let bytes = source.as_bytes();
        while cursor < end {
            let start = cursor;
            cursor += 1;
            match bytes[start as usize] {
                byte @ (b'\r' | b'\n') => {
                    if byte == b'\r' && cursor < end && bytes[cursor as usize] == b'\n' {
                        cursor += 1;
                    }
                    self.before_transition(source, start, false);
                    self.sequence_margin = 0;
                    self.reserved_word = None;
                    self.pending_indent = None;
                    self.line_start = cursor;
                }
                b' ' | b'\t' => {
                    while cursor < end && matches!(bytes[cursor as usize], b' ' | b'\t') {
                        cursor += 1;
                    }
                    self.before_transition(source, start, false);
                    self.whitespace(source, start, cursor);
                }
                _ => {}
            }
        }
    }

    #[inline]
    fn before_transition(&mut self, source: &str, start: u32, is_key: bool) -> bool {
        self.is_key = is_key;
        if self.pending_mapping.is_none() && self.pending_indent.is_none() {
            return false;
        }
        self.resolve_prefix(source, start)
    }

    fn resolve_prefix(&mut self, source: &str, start: u32) -> bool {
        let before_mapping = self.before_mapping(start);
        // Token-only markers and node properties can pass without an
        // event. Resolve their prefix before the next transition when
        // it reaches the current block's column.
        if let Some(id) = self.pending_indent {
            let indent = &self.layers[id].range;
            if indent.end < start
                && self
                    .frames
                    .last()
                    .is_none_or(|frame| frame.column <= indent.end - indent.start)
            {
                self.settle_indent(source, indent.end, false);
            }
        }
        before_mapping
    }

    pub(super) fn visit(
        &mut self,
        source: &str,
        kind: SyntaxEvent,
        start: u32,
        end: u32,
        is_key: bool,
    ) {
        let before_mapping = self.before_transition(source, start, is_key);
        let margin = std::mem::take(&mut self.sequence_margin);
        if is_key {
            // An empty explicit key has no scalar event. Once its value has
            // started, a key on the same frame begins a new pair.
            let explicit = self
                .frames
                .last_mut()
                .filter(|frame| frame.value.is_none())
                .and_then(|frame| frame.explicit_key.as_mut());
            if let Some((_, state)) = explicit
                && *state == ExplicitKey::Pending
            {
                *state = match kind {
                    SyntaxEvent::Scalar(scalar) if scalar.style == ScalarStyle::Plain => {
                        ExplicitKey::Plain
                    }
                    _ => ExplicitKey::Closed,
                };
            } else {
                self.end_pair(self.entry_start(source, start));
            }
        }
        // Explicit flow pairs wrap the implicit scalar pair through its
        // value. A collection key starts its own scope after the indicator.
        if matches!(kind, SyntaxEvent::CollectionStart { .. }) {
            if self.frames.last().is_some_and(|frame| {
                frame.flow && frame.explicit_key.is_some() && frame.value.is_none()
            }) {
                self.end_pair(start);
            }
        } else if is_key
            && start < end
            && matches!(kind, SyntaxEvent::Scalar(_))
            && self.frames.last().is_some_and(|frame| frame.flow)
        {
            let pair = self.open(start, scopes!("meta.flow.map.implicit.yaml"));
            if let Some(frame) = self.frames.last_mut() {
                frame.pair = Some(pair);
            }
        }

        match kind {
            // Only header directives can change the document version. During
            // recovery a directive can also occur inside an open collection.
            SyntaxEvent::Directive if self.document.is_some() => {
                self.layer(start, end, scopes!("meta.directives.yaml"));
            }
            SyntaxEvent::Directive => {
                self.directive(&source[indices(ByteRange { start, end })], start)
            }
            SyntaxEvent::DocumentStart => {
                self.close_directives(start);
                self.document = Some(self.open(start, scopes!("meta.document.yaml")));
            }
            SyntaxEvent::DocumentEnd => {
                if let Some(id) = self.block_scalar.take() {
                    self.close(id, start);
                }
                if let Some(id) = self.document.take() {
                    let stop = self.block_scope_end(source, start);
                    self.close(id, stop);
                }
                // Older grammars retain the version across document markers.
                if let Some((Version::V1_2 | Version::V1_3, id)) = self.version {
                    self.close(id, start);
                    self.version = None;
                }
            }
            SyntaxEvent::StreamEnd => {
                self.close_directives(end);
                if let Some((_, id)) = self.version.take() {
                    self.close(id, end);
                }
            }
            SyntaxEvent::CollectionStart { mapping, style } => {
                let flow = !matches!(style, CollectionStyle::Block);
                let scopes: Scopes = match (mapping, style) {
                    (true, CollectionStyle::Block) => scopes!("meta.mapping.yaml"),
                    (true, CollectionStyle::Flow) => scopes!("meta.flow.mapping.yaml"),
                    (false, CollectionStyle::Block) => scopes!("meta.block.sequence.yaml"),
                    (false, CollectionStyle::Flow) => scopes!("meta.flow.sequence.yaml"),
                };
                // Flow keys and values start at their opening delimiters.
                // Resolve the surrounding block prefix before entering flow.
                if matches!(style, CollectionStyle::Flow) {
                    self.settle_indent(source, start, !is_key);
                }
                // The compact block collection owns the spaces after its
                // parent indicator, not the indicator itself.
                let delayed = if mapping && !flow {
                    self.empty_flow_key(source, start)
                } else {
                    None
                };
                let prefix = if !flow && delayed.is_none() {
                    self.compact_block_prefix(source, start, mapping)
                } else {
                    None
                };
                let layer = self.open(delayed.unwrap_or(start), scopes);
                if delayed.is_some() {
                    self.pending_mapping = Some(self.frames.len());
                }
                if !flow {
                    self.remember_indent(layer, mapping);
                }
                let mut column = start.saturating_sub(self.line_start);
                // A dedent to an existing sequence resumes that frame. If
                // the parser opens a new sequence instead, the dash fell
                // between levels. TextMate keeps the previous margin.
                if !flow && !mapping {
                    column = column.max(margin);
                }
                self.frames.push(Frame {
                    layer,
                    value: None,
                    value_content_start: None,
                    pair: None,
                    explicit_key: None,
                    explicit_block_value: false,
                    flow,
                    mapping,
                    column,
                });
                if let Some(prefix) = prefix {
                    self.write_block_columns(prefix, start - prefix, self.frames.len() - 1);
                }
                // Block collections own their first item's leading
                // indentation when reported at the first token.
                if matches!(style, CollectionStyle::Block) {
                    self.settle_indent(source, start, false);
                }
            }
            SyntaxEvent::CollectionEnd => {
                let pair_end = if self.frames.last().is_some_and(|frame| !frame.flow) {
                    self.block_scope_end(source, start)
                } else {
                    start
                };
                self.end_pair(pair_end);
                if let Some(frame) = self.frames.pop() {
                    if !frame.flow && !frame.mapping {
                        self.sequence_margin = frame.column;
                    }
                    let scope_end = if frame.flow {
                        end
                    } else {
                        self.block_scope_end(source, end)
                    };
                    self.close(frame.layer, scope_end);
                }
            }
            SyntaxEvent::MappingKey => {
                let Some(frame) = self.frames.last() else {
                    return;
                };
                let flow = frame.flow;
                self.end_pair(start);
                let scopes: Scopes = if flow {
                    scopes!("meta.flow.map.explicit.yaml")
                } else {
                    scopes!("meta.map.explicit.yaml")
                };
                let key = self.open(start, scopes);
                if let Some(frame) = self.frames.last_mut() {
                    frame.explicit_key = Some((key, ExplicitKey::Pending));
                }
            }
            SyntaxEvent::MappingValue if before_mapping => {}
            SyntaxEvent::MappingValue => {
                let explicit_key = self
                    .frames
                    .last_mut()
                    .filter(|frame| !frame.flow)
                    .and_then(|frame| frame.explicit_key.take());
                if let Some((key, _)) = explicit_key {
                    self.close(key, start);
                }
                // An empty key has no scalar event. A colon still closes the
                // previous value before opening the new one.
                if let Some(value) = self.frames.last_mut().and_then(|frame| frame.value.take()) {
                    self.close(value, start);
                }
                if let Some(flow) = self.frames.last().map(|frame| frame.flow) {
                    let scopes: Scopes = if flow {
                        scopes!("meta.flow.pair.value.yaml")
                    } else {
                        scopes!("meta.map.value.yaml")
                    };
                    let value = self.open(start, scopes);
                    if let Some(frame) = self.frames.last_mut() {
                        frame.value = Some(value);
                        frame.explicit_block_value = explicit_key.is_some();
                        frame.value_content_start = None;
                    }
                }
            }
            SyntaxEvent::BlockHeader => {
                if let Some(id) = self.block_scalar.take() {
                    self.close(id, start);
                }
                self.settle_indent(source, start, true);
                self.block_scalar = Some(self.open(start, scopes!("meta.scalar.yaml")));
            }
            SyntaxEvent::BlockBody(body) => self.block_body(source, start, end, body),
            // The unrecognized text after an empty flow key has no scalar
            // scope. Its trailing spaces are ordinary separators.
            SyntaxEvent::Scalar(scalar)
                if !is_key && scalar.style == ScalarStyle::Plain && !before_mapping =>
            {
                self.plain_trailing_space(source, end);
            }
            SyntaxEvent::Comment => {
                // In a continued explicit plain key, the block has already
                // consumed the indentation. A hash at that column has no
                // separating space, so TextMate keeps reading the key.
                if let Some(frame) = self.frames.last_mut()
                    && !frame.flow
                    && let Some((_, state)) = &mut frame.explicit_key
                    && *state == ExplicitKey::Plain
                {
                    self.is_key = start <= self.line_start + frame.column;
                    if !self.is_key {
                        *state = ExplicitKey::Closed;
                    }
                }
            }
            SyntaxEvent::FlowEntry => {
                self.end_pair(start);
            }
            _ => {}
        }
        // Zero-width collection transitions at this offset belong to the
        // following token, whereas the whitespace was emitted before them.
        if end > start && !matches!(kind, SyntaxEvent::Comment) {
            self.settle_indent(
                source,
                start,
                matches!(kind, SyntaxEvent::Scalar(_) | SyntaxEvent::BlockBody(_)) && !is_key,
            );
            if let SyntaxEvent::Scalar(scalar) = kind
                && scalar.multiline
                && !self.frames.is_empty()
            {
                // Multiline scalars carry their own line breaks, so no
                // whitespace event will visit their continuation prefixes.
                for offset in line_breaks(&source[indices(ByteRange { start, end })]) {
                    self.line_start = start + offset as u32 + 1;
                    self.line_prefix(source, self.line_start, end);
                }
            }
        }
    }

    // Blocks and documents keep their scopes through trailing comments
    // and blank lines. Several parents may end at the same parser offset.
    fn block_scope_end(&mut self, source: &str, end: u32) -> u32 {
        if let Some(trivia) = &self.trailing_trivia
            && (trivia.start..=trivia.end).contains(&end)
        {
            return trivia.end;
        }
        let next = skip_trivia(source.as_bytes(), end as usize);
        let to = complete_lines_end(source, end as usize, next) as u32;
        self.trailing_trivia = Some((end..to).into());
        to
    }

    fn plain_trailing_space(&mut self, source: &str, end: u32) {
        // Keep padding on complete lines and at EOF. Indentation before
        // the next token is outside this scalar, even after blank lines.
        let mut next = end as usize;
        let mut stop = next;
        let mut first_space = source.len();
        while let Some(byte) = source.as_bytes().get(next) {
            match byte {
                b' ' | b'\t' => first_space = first_space.min(next),
                b'\r' | b'\n' => stop = next + 1,
                _ => break,
            }
            next += 1;
        }
        if next == source.len() {
            stop = next;
        }
        if first_space < stop {
            let scopes: Scopes = if self.frames.last().is_some_and(|frame| frame.flow) {
                scopes!("string.unquoted.plain.in.yaml")
            } else {
                scopes!("string.unquoted.plain.out.yaml")
            };
            self.layer(end, stop as u32, scopes);
        }
    }

    #[inline]
    pub(super) fn into_parts(
        mut self,
        size: u32,
    ) -> (Builder, impl Iterator<Item = (ByteRange, Scopes)>) {
        self.builder
            .push_layer((0..size).into(), scopes!("source.yaml", "meta.stream.yaml"));
        let contexts = self
            .layers
            .into_iter()
            .filter(|layer| !layer.range.is_empty() && !layer.scopes.is_empty())
            .map(|layer| (layer.range, layer.scopes));
        (self.builder, contexts)
    }
}

fn append_scopes(stack: &mut Vec<&'static str>, scopes: Scopes) {
    // Structural layers usually contribute one name. Push it directly
    // without computing the length of the sequence for each ancestor.
    scopes.iter().for_each(|name| stack.push(name));
}

fn parent_stack(
    stack: &mut Vec<&'static str>,
    version: Option<(Version, usize)>,
    ancestors: &[Frame],
    layers: &[Layer],
) {
    stack.clear();
    // Reserve enough space for a typical mapping and its enclosing document.
    stack.reserve(8);
    stack.extend(["source.yaml", "meta.stream.yaml"]);
    if let Some((version, _)) = version {
        append_scopes(stack, version.scopes());
    }
    stack.push("meta.document.yaml");
    for ancestor in ancestors {
        append_scopes(stack, layers[ancestor.layer].scopes);
        if let Some((key, _)) = ancestor.explicit_key {
            append_scopes(stack, layers[key].scopes);
        }
        if let Some(value) = ancestor.value {
            append_scopes(stack, layers[value].scopes);
        }
    }
}

// Keep horizontal space through EOF or a line break, excluding the
// separator or indentation before the next non-empty line's text.
fn complete_lines_end(source: &str, start: usize, next: usize) -> usize {
    if next == source.len() {
        next
    } else {
        start + source[start..next].trim_end_matches([' ', '\t']).len()
    }
}
