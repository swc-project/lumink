use std::{ops::ControlFlow, range::Range};

use memchr::{memchr, memchr2};
use swc_next_simd::memchr::AsciiByteSet;

use crate::{
    BlockBody, CollectionKind, CollectionStyle, Event, EventKind, EventSink, Scalar, ScalarStyle,
};

/// Send source-backed syntax events to a consumer without building a tree.
/// This call finishes pending scalars and closes open collections at EOF.
/// Source offsets and indentation must fit in a `u32`.
pub fn parse(source: &str, sink: &mut (impl EventSink + ?Sized)) {
    let mut parser = Parser {
        sink,
        flow: CollectionStack::new(),
        after_json_node: false,
        block_collections: CollectionStack::new(),
        pending_parent: None,
        block: None,
        plain: None,
        quote: None,
    };
    let bytes = source.as_bytes();
    let mut start = 0;
    while start < bytes.len() {
        let end = memchr2(b'\r', b'\n', &bytes[start..]).map_or(bytes.len(), |n| start + n);
        let next = match &bytes[end..] {
            [b'\r', b'\n', ..] => end + 2,
            [_, ..] => end + 1,
            [] => end,
        };
        parser.line(&bytes[start..end], start as u32, next as u32);
        start = next;
    }
    parser.finish_block();
    parser.finish_plain();
    let eof = start as u32;
    parser.finish_quote(eof);
    parser.close_document(eof);
}

// The scanner uses usize to index a line slice. Source offsets and
// indentation columns use u32 throughout the parser and its events.
fn source_range(offset: u32, local: std::ops::Range<usize>) -> Range<u32> {
    Range {
        start: offset + local.start as u32,
        end: offset + local.end as u32,
    }
}

#[derive(Clone, Copy)]
enum Flow {
    Sequence,
    SequenceKey,
    MappingKey,
    MappingValue,
}

impl Flow {
    fn is_key(self, has_colon: bool) -> bool {
        match self {
            Self::Sequence => has_colon,
            Self::SequenceKey | Self::MappingKey => true,
            Self::MappingValue => false,
        }
    }

    fn indicator(&mut self, byte: u8) {
        *self = match (*self, byte) {
            (Self::Sequence | Self::SequenceKey, b'?') => Self::SequenceKey,
            (Self::Sequence | Self::SequenceKey, _) => Self::Sequence,
            (_, b':') => Self::MappingValue,
            _ => Self::MappingKey,
        };
    }
}

struct BlockScalar {
    min_indent: u32,
    indent: Option<u32>,
    explicit_indent: bool,
    range: Range<u32>,
}

impl BlockScalar {
    fn new(header: &[u8], parent: Option<u32>, start: u32) -> Self {
        let indent = header
            .iter()
            .find(|b| matches!(b, b'1'..=b'9'))
            .map(|&n| parent.unwrap_or(0) + u32::from(n - b'0'));
        Self {
            min_indent: parent.map_or(0, |column| column + 1),
            indent,
            explicit_indent: indent.is_some(),
            range: Range { start, end: start },
        }
    }

    fn advance(&mut self, indent: u32, blank: bool, end: u32) -> bool {
        if !blank {
            if indent < self.indent.unwrap_or(self.min_indent) {
                return false;
            }
            self.indent.get_or_insert(indent);
        }
        self.range.end = end;
        true
    }
}

// Delay one plain scalar until the following line establishes its end.
struct PlainScalar {
    multiline: bool,
    continuation: Continuation,
    range: Range<u32>,
    key: bool,
}

// Block and sequence continuations store the minimum indentation. Only a
// sequence item can fold an indented dash into its plain scalar.
enum Continuation {
    Block(u32),
    Sequence(u32),
    Flow,
}

// The source span can end before the scanner reaches a separator or comment.
struct ScalarLine {
    end: usize,
    stop: usize,
}

// Keep plain probes small. Scans that can encounter quotes also record
// the style and escapes so callers never need to inspect the opener again.
struct ScannedScalar {
    line: ScalarLine,
    style: ScalarStyle,
    has_escapes: bool,
}

impl ScannedScalar {
    fn plain(line: ScalarLine) -> Self {
        Self {
            line,
            style: ScalarStyle::Plain,
            has_escapes: false,
        }
    }
}

struct PlainProbe {
    start: usize,
    line: ScalarLine,
}

struct QuotedScalar {
    has_escapes: bool,
    first_line: Range<u32>,
    mark: u8,
    key: bool,
}

// Keep the current collection next to the parser state. A flat document
// needs no allocation, and only nested collections spill their parents.
struct CollectionStack<T> {
    current: Option<T>,
    parents: Vec<T>,
}

impl<T> CollectionStack<T> {
    fn new() -> Self {
        Self {
            current: None,
            parents: Vec::new(),
        }
    }

    fn is_empty(&self) -> bool {
        self.current.is_none()
    }

    fn last(&self) -> Option<&T> {
        self.current.as_ref()
    }

    fn last_mut(&mut self) -> Option<&mut T> {
        self.current.as_mut()
    }

    fn push(&mut self, item: T) {
        if let Some(parent) = self.current.replace(item) {
            self.parents.push(parent);
        }
    }

    fn pop(&mut self) -> Option<T> {
        let item = self.current.take()?;
        self.current = self.parents.pop();
        Some(item)
    }
}

struct Parser<'a, S: ?Sized> {
    sink: &'a mut S,
    flow: CollectionStack<Flow>,
    after_json_node: bool,
    block_collections: CollectionStack<(u32, CollectionKind)>,
    pending_parent: Option<u32>,
    block: Option<BlockScalar>,
    plain: Option<PlainScalar>,
    quote: Option<QuotedScalar>,
}

impl<S: EventSink + ?Sized> Parser<'_, S> {
    fn event(&mut self, kind: EventKind, range: Range<u32>, is_key: bool) {
        self.sink.emit(Event {
            kind,
            range,
            is_key,
        });
    }

    fn close_document(&mut self, at: u32) {
        while self.flow.pop().is_some() {
            self.event(EventKind::CollectionEnd, (at..at).into(), false);
        }
        self.close_block_collections(at, |_, _| true);
    }

    fn close_block_collections(&mut self, at: u32, close: impl Fn(u32, CollectionKind) -> bool) {
        while self
            .block_collections
            .last()
            .is_some_and(|&(column, kind)| close(column, kind))
        {
            self.block_collections.pop();
            self.event(EventKind::CollectionEnd, (at..at).into(), false);
        }
    }

    fn block_collection(&mut self, offset: u32, column: usize, kind: CollectionKind, key: bool) {
        let column = column as u32;
        let at = offset + column;
        // A sequence can share the column of the mapping that owns it.
        // On the next key, close the sequence before checking for that map.
        self.close_block_collections(at, |current, previous| {
            current > column
                || (current == column
                    && previous == CollectionKind::Sequence
                    && kind == CollectionKind::Mapping)
        });
        if self.block_collections.last() == Some(&(column, kind)) {
            return;
        }
        self.block_collections.push((column, kind));
        self.event(
            EventKind::CollectionStart {
                kind,
                style: CollectionStyle::Block,
            },
            (at..at).into(),
            key,
        );
    }

    fn mapping_value(&mut self, offset: u32, column: usize) {
        self.item(EventKind::MappingValue, offset, column, column + 1);
    }

    fn finish_block(&mut self) {
        let Some(block) = self.block.take() else {
            return;
        };
        let body = BlockBody {
            content_indent: block.indent.unwrap_or(block.min_indent),
            explicit_indent: block.explicit_indent,
        };
        self.event(EventKind::BlockBody(body), block.range, false);
    }

    fn finish_quote(&mut self, end: u32) {
        let Some(quote) = self.quote.take() else {
            return;
        };
        self.event(
            EventKind::Scalar(Scalar {
                style: scalar_style(quote.mark),
                multiline: end > quote.first_line.end,
                has_escapes: quote.has_escapes,
            }),
            Range {
                start: quote.first_line.start,
                end,
            },
            quote.key,
        );
    }

    #[inline]
    fn scalar_line(
        &mut self,
        line: &[u8],
        offset: u32,
        start: usize,
        flow: bool,
        key: bool,
    ) -> Option<ScannedScalar> {
        let mark = line[start];
        let style = scalar_style(mark);
        if style == ScalarStyle::Plain {
            return Some(ScannedScalar::plain(plain_end(line, start, flow)));
        }
        let mut has_escapes = false;
        match quoted_end(line, start + 1, mark, &mut has_escapes) {
            Some(end) => Some(ScannedScalar {
                line: ScalarLine {
                    end,
                    stop: skip_space(line, end),
                },
                style,
                has_escapes,
            }),
            None => {
                self.quote = Some(QuotedScalar {
                    has_escapes,
                    first_line: source_range(offset, start..line.len()),
                    mark,
                    key,
                });
                None
            }
        }
    }

    fn finish_plain(&mut self) {
        if let Some(plain) = self.plain.take() {
            self.event(
                EventKind::Scalar(Scalar {
                    style: ScalarStyle::Plain,
                    multiline: plain.multiline,
                    has_escapes: false,
                }),
                plain.range,
                plain.key,
            );
        }
    }

    fn continue_plain(
        &mut self,
        line: &[u8],
        offset: u32,
        indent: u32,
        at: usize,
    ) -> ControlFlow<(), Option<PlainProbe>> {
        let Some(plain) = &mut self.plain else {
            return ControlFlow::Continue(None);
        };
        if at == line.len() {
            return ControlFlow::Break(());
        }
        let (min_indent, can_fold_dash) = match plain.continuation {
            Continuation::Block(min_indent) => (min_indent, false),
            Continuation::Sequence(min_indent) => (min_indent, true),
            Continuation::Flow => {
                // Flow delimiters end the node regardless of indentation.
                let scalar = plain_end(line, at, true);
                if scalar.end > at {
                    plain.multiline = true;
                    plain.range.end = offset + scalar.end as u32;
                }
                if scalar.stop == line.len() {
                    return ControlFlow::Break(());
                }
                self.finish_plain();
                self.flow_entries(line, offset, scalar.stop, false);
                return ControlFlow::Break(());
            }
        };
        // An indented dash can continue an existing sequence item's scalar.
        // A dash at the owner's indentation still begins a sibling.
        if indent < min_indent
            || line[at] == b'#'
            || (!can_fold_dash && has_indicator(line, at, b"-"))
            || has_indicator(line, at, b"?")
        {
            self.finish_plain();
            return ControlFlow::Continue(None);
        }
        // An indented mapping entry cannot be folded into the scalar.
        // Continuation text does not open a fresh quote, tag or anchor.
        let scalar = plain_end(line, at, false);
        if scalar.end == at || mapping_separator(line, scalar.stop, false) {
            self.finish_plain();
            return ControlFlow::Continue(Some(PlainProbe {
                start: at,
                line: scalar,
            }));
        }
        plain.multiline = true;
        plain.range.end = offset + scalar.end as u32;
        if scalar.stop < line.len() {
            self.finish_plain();
            self.comment(line, offset, scalar.stop);
        }
        ControlFlow::Break(())
    }

    fn line(&mut self, line: &[u8], offset: u32, next_line: u32) {
        let indent = indentation(line);
        let mut at = skip_space(line, indent);
        let indent = indent as u32;
        let document_end = at == 0 && has_indicator(line, at, b"...");
        let document_marker = document_end || (at == 0 && has_indicator(line, at, b"---"));
        if let Some(block) = &mut self.block {
            if !document_marker && block.advance(indent, at == line.len(), next_line) {
                return;
            }
            self.finish_block();
        }

        if document_marker {
            self.finish_plain();
            self.finish_quote(offset);
        }
        let ControlFlow::Continue(probe) = self.continue_plain(line, offset, indent, at) else {
            return;
        };

        if let Some(quote) = &mut self.quote {
            let Some(end) = quoted_end(line, 0, quote.mark, &mut quote.has_escapes) else {
                return;
            };
            let next = skip_space(line, end);
            if let Some(flow) = self.flow.last() {
                quote.key = flow.is_key(line.get(next) == Some(&b':'));
            }
            self.finish_quote(offset + end as u32);
            if self.flow.is_empty() {
                self.comment(line, offset, next);
            } else {
                self.after_json_node = true;
                self.flow_entries(line, offset, next, false);
            }
            return;
        }

        // A top-level marker is also a recovery boundary for an unclosed flow.
        if document_marker {
            self.close_document(offset);
            self.after_json_node = false;
            self.pending_parent = None;
            let marker = if document_end {
                EventKind::DocumentEnd
            } else {
                EventKind::DocumentStart
            };
            self.item(marker, offset, at, at + 3);
            at = skip_space(line, at + 3);
            if document_end {
                self.comment(line, offset, at);
                return;
            }
        } else if self.flow.is_empty() && indent == 0 && line.get(at) == Some(&b'%') {
            let end = line
                .iter()
                .enumerate()
                .skip(at + 1)
                .find(|&(idx, &b)| b == b'#' && line[idx - 1].is_ascii_whitespace())
                .map_or(line.len(), |(idx, _)| idx);
            self.item(EventKind::Directive, offset, at, trimmed_end(line, at, end));
            self.comment(line, offset, end);
            return;
        }

        if self.flow.is_empty() {
            if matches!(line.get(at), None | Some(b'#')) {
                self.comment(line, offset, at);
                return;
            }
            self.close_block_collections(offset, |column, _| column > at as u32);
            self.block_entry(line, offset, next_line, indent, at, probe);
        } else {
            self.flow_entries(line, offset, at, false);
        }
    }

    fn sequence_prefix(
        &mut self,
        line: &[u8],
        offset: u32,
        at: &mut usize,
        mut key: bool,
    ) -> Option<u32> {
        let mut column = None;
        while has_indicator(line, *at, b"-") {
            column = Some(*at as u32);
            self.block_collection(offset, *at, CollectionKind::Sequence, key);
            key = false;
            self.item(EventKind::SequenceEntry, offset, *at, *at + 1);
            *at = skip_space(line, *at + 1);
        }
        column
    }

    fn block_entry(
        &mut self,
        line: &[u8],
        offset: u32,
        next_line: u32,
        indent: u32,
        mut at: usize,
        probe: Option<PlainProbe>,
    ) {
        // A property's line need not have the same indentation as the
        // following block header. The owning indicator determines its base.
        let mut parent_indent = self.pending_parent.take().filter(|&parent| parent < indent);
        let mut sequence_column = self.sequence_prefix(line, offset, &mut at, false);
        let mut explicit_key = has_indicator(line, at, b"?");
        if explicit_key || has_indicator(line, at, b":") {
            parent_indent = Some(at as u32);
            self.block_collection(offset, at, CollectionKind::Mapping, false);
            if explicit_key {
                self.item(EventKind::MappingKey, offset, at, at + 1);
            } else {
                self.mapping_value(offset, at);
            }
            at = skip_space(line, at + 1);
            // An explicit key or value may open a compact sequence.
            sequence_column = self.sequence_prefix(line, offset, &mut at, explicit_key);
            if sequence_column.is_some() {
                explicit_key = false;
            }
        }
        let parent_indent = sequence_column.or(parent_indent);
        // A block map starts at the first property on its key's line. Delay
        // emitting the properties until we know whether a separator follows.
        let properties = at;
        while let Some((_, end)) = property(line, at) {
            at = skip_space(line, end);
        }
        let scalar = match line.get(at) {
            None | Some(b'[' | b'{' | b'|' | b'>' | b'#') => None,
            Some(mark) => match probe {
                Some(probe) if probe.start == at && !matches!(mark, b'\'' | b'"') => {
                    Some(ScannedScalar::plain(probe.line))
                }
                _ => self.scalar_line(line, offset, at, false, explicit_key),
            },
        };
        let separator = match &scalar {
            Some(s) => mapping_separator(line, s.line.stop, false).then_some(s.line.stop),
            None => flow_key_separator(line, at),
        };
        if separator.is_some() {
            // A compact key after an explicit indicator starts a nested
            // mapping at the node, not at the outer indicator's column.
            self.block_collection(offset, properties, CollectionKind::Mapping, explicit_key);
        }
        if properties != at {
            // An alias or a property-only key has no scalar event of its own.
            let key = separator == Some(at) || (explicit_key && line[properties] == b'*');
            self.properties(line, offset, properties, key);
        }

        if let Some(separator) = separator {
            if let Some(scalar) = scalar {
                self.scalar(offset, at, scalar, true);
            } else {
                self.flow_entries(line, offset, at, true);
            }
            self.mapping_value(offset, separator);
            self.block_value(
                line,
                offset,
                next_line,
                properties as u32,
                skip_space(line, separator + 1),
            );
            return;
        }

        match line.get(at).copied() {
            Some(b'[' | b'{') => self.flow_entries(line, offset, at, explicit_key),
            Some(b'|' | b'>') => {
                self.block_header(line, offset, next_line, parent_indent, at, explicit_key)
            }
            Some(b'#') | None => {
                self.pending_parent = parent_indent;
                self.comment(line, offset, at);
            }
            _ => {
                let Some(scalar) = scalar else {
                    return;
                };
                // A scalar starting on its own line can fold subsequent
                // lines at the same indentation, including column zero.
                let continuation = if let Some(column) = sequence_column {
                    Continuation::Sequence(column + 1)
                } else if properties as u32 != indent {
                    Continuation::Block(parent_indent.map_or(indent, |column| column + 1))
                } else {
                    Continuation::Block(indent)
                };
                self.block_plain(line, offset, at, scalar, continuation, explicit_key);
            }
        }
    }

    fn block_value(&mut self, line: &[u8], offset: u32, next_line: u32, parent: u32, at: usize) {
        let at = if matches!(line.get(at), Some(b'!' | b'&' | b'*')) {
            self.properties(line, offset, at, false)
        } else {
            at
        };
        match line.get(at).copied() {
            Some(b'[' | b'{') => self.flow_entries(line, offset, at, false),
            Some(b'|' | b'>') => {
                self.block_header(line, offset, next_line, Some(parent), at, false)
            }
            Some(b'#') | None => {
                self.pending_parent = Some(parent);
                self.comment(line, offset, at);
            }
            _ => {
                let Some(scalar) = self.scalar_line(line, offset, at, false, false) else {
                    return;
                };
                self.block_plain(
                    line,
                    offset,
                    at,
                    scalar,
                    Continuation::Block(parent + 1),
                    false,
                );
            }
        }
    }

    fn block_plain(
        &mut self,
        line: &[u8],
        offset: u32,
        at: usize,
        scalar: ScannedScalar,
        continuation: Continuation,
        key: bool,
    ) {
        let ScalarLine {
            end,
            stop: trailing,
        } = scalar.line;
        if at < end && trailing == line.len() && scalar.style == ScalarStyle::Plain {
            self.plain = Some(PlainScalar {
                multiline: false,
                continuation,
                range: source_range(offset, at..end),
                key,
            });
        } else {
            self.scalar(offset, at, scalar, key);
            self.comment(line, offset, trailing);
        }
    }

    fn block_header(
        &mut self,
        line: &[u8],
        offset: u32,
        next_line: u32,
        parent: Option<u32>,
        at: usize,
        key: bool,
    ) {
        let mut end = at + 1;
        while matches!(line.get(end), Some(b'1'..=b'9' | b'+' | b'-')) {
            end += 1;
        }
        self.event(EventKind::BlockHeader, source_range(offset, at..end), key);
        self.block = Some(BlockScalar::new(&line[at + 1..end], parent, next_line));
        self.comment(line, offset, skip_space(line, end));
    }

    fn flow_entries(&mut self, line: &[u8], offset: u32, mut at: usize, key: bool) {
        // Only a quoted scalar or closing delimiter can precede an adjacent
        // colon. Comments and whitespace preserve that role across lines.
        let mut after_json = std::mem::take(&mut self.after_json_node);
        while let Some(b) = line.get(at).copied() {
            after_json = match b {
                b' ' | b'\t' => {
                    at += 1;
                    continue;
                }
                b'#' => {
                    self.comment(line, offset, at);
                    break;
                }
                b'[' | b'{' => {
                    self.event(
                        EventKind::CollectionStart {
                            kind: if b == b'{' {
                                CollectionKind::Mapping
                            } else {
                                CollectionKind::Sequence
                            },
                            style: CollectionStyle::Flow,
                        },
                        source_range(offset, at..at + 1),
                        self.flow.last().map_or(key, |flow| flow.is_key(false)),
                    );
                    self.flow.push(if b == b'[' {
                        Flow::Sequence
                    } else {
                        Flow::MappingKey
                    });
                    at += 1;
                    false
                }
                b']' | b'}' => {
                    // Recover from mismatched closers by closing one level.
                    self.event(
                        EventKind::CollectionEnd,
                        source_range(offset, at..at + 1),
                        false,
                    );
                    self.flow.pop();
                    at += 1;
                    if self.flow.is_empty() {
                        self.comment(line, offset, skip_space(line, at));
                        return;
                    }
                    true
                }
                b',' | b':' | b'?'
                    if b == b',' || (b == b':' && after_json) || separated(line, at + 1, true) =>
                {
                    let event = match b {
                        b',' => EventKind::FlowEntry,
                        b':' => EventKind::MappingValue,
                        _ => EventKind::MappingKey,
                    };
                    self.item(event, offset, at, at + 1);
                    if let Some(context) = self.flow.last_mut() {
                        context.indicator(b);
                    }
                    at += 1;
                    false
                }
                b'!' | b'&' | b'*' => {
                    let key = b == b'*' && self.flow.last().is_some_and(|flow| flow.is_key(false));
                    at = self.properties(line, offset, at, key);
                    false
                }
                _ => {
                    let key = self.flow.last().is_some_and(|flow| flow.is_key(false));
                    let Some(scalar) = self.scalar_line(line, offset, at, true, key) else {
                        return;
                    };
                    let ScalarLine { end, stop: colon } = scalar.line;
                    if end == at {
                        after_json = false;
                        at += 1;
                        continue;
                    }
                    let quoted = scalar.style != ScalarStyle::Plain;
                    // Flow sequences can contain implicit mapping pairs, too.
                    let key = key
                        || (matches!(self.flow.last(), Some(Flow::Sequence))
                            && line.get(colon) == Some(&b':')
                            && (quoted || separated(line, colon + 1, true)));
                    if !quoted && colon == line.len() {
                        self.plain = Some(PlainScalar {
                            multiline: false,
                            continuation: Continuation::Flow,
                            range: source_range(offset, at..end),
                            key,
                        });
                        return;
                    }
                    self.scalar(offset, at, scalar, key);
                    at = colon;
                    quoted
                }
            };
        }
        self.after_json_node = after_json;
    }

    fn properties(&mut self, line: &[u8], offset: u32, mut at: usize, mut key: bool) -> usize {
        while let Some((kind, end)) = property(line, at) {
            self.event(kind, source_range(offset, at..end), key);
            key = false;
            at = skip_space(line, end);
        }
        at
    }

    fn comment(&mut self, line: &[u8], offset: u32, at: usize) {
        if line.get(at) == Some(&b'#') {
            self.item(EventKind::Comment, offset, at, line.len());
        }
    }

    fn scalar(&mut self, offset: u32, start: usize, scalar: ScannedScalar, key: bool) {
        let end = scalar.line.end;
        if start < end {
            self.event(
                EventKind::Scalar(Scalar {
                    style: scalar.style,
                    multiline: false,
                    has_escapes: scalar.has_escapes,
                }),
                source_range(offset, start..end),
                key,
            );
        }
    }

    fn item(&mut self, kind: EventKind, offset: u32, start: usize, end: usize) {
        self.event(kind, source_range(offset, start..end), false);
    }
}

fn scalar_style(first: u8) -> ScalarStyle {
    match first {
        b'\'' => ScalarStyle::SingleQuoted,
        b'"' => ScalarStyle::DoubleQuoted,
        _ => ScalarStyle::Plain,
    }
}

fn property(line: &[u8], at: usize) -> Option<(EventKind, usize)> {
    let kind = match line.get(at)? {
        b'&' => EventKind::Anchor,
        b'*' => EventKind::Alias,
        b'!' => EventKind::Tag,
        _ => return None,
    };
    let mut end = at + 1;
    if kind == EventKind::Tag && line.get(end) == Some(&b'<') {
        end = memchr(b'>', &line[end + 1..]).map_or(line.len(), |len| end + 2 + len);
    } else {
        while line
            .get(end)
            .is_some_and(|&c| !c.is_ascii_whitespace() && !flow_delimiter(c))
        {
            end += 1;
        }
    }
    Some((kind, end))
}

// An implicit block key must finish on its starting line. Probe only the
// outer flow node, so a nested pair or quoted delimiter cannot open a map.
fn flow_key_separator(line: &[u8], start: usize) -> Option<usize> {
    let closer = match line.get(start)? {
        b'[' => b']',
        b'{' => b'}',
        _ => return None,
    };
    let mut nested = 0;
    let mut at = start + 1;
    loop {
        let byte = *line.get(at)?;
        let previous = line[at - 1];
        at += 1;
        match byte {
            b'[' | b'{' => nested += 1,
            b']' | b'}' if nested > 0 => nested -= 1,
            b']' | b'}' if byte == closer => break,
            b']' | b'}' => return None,
            b'#' if previous.is_ascii_whitespace() || b"[{,".contains(&previous) => return None,
            b'\'' | b'"' if b"[{,:? \t".contains(&previous) => {
                let mut ignored = false;
                at = quoted_end(line, at, byte, &mut ignored)?;
            }
            _ => {}
        }
    }
    while matches!(line.get(at), Some(b' ' | b'\t')) {
        at += 1;
    }
    (line.get(at) == Some(&b':') && matches!(line.get(at + 1), None | Some(b' ' | b'\t')))
        .then_some(at)
}

fn quoted_end(line: &[u8], start: usize, quote: u8, has_escapes: &mut bool) -> Option<usize> {
    // Advance the suffix past each escape. Only the closing quote needs
    // an offset in the original line.
    let mut rest = &line[start..];
    if quote == b'"' {
        loop {
            let pos = memchr2(b'"', b'\\', rest)?;
            if rest[pos] == b'"' {
                return Some(line.len() - rest.len() + pos + 1);
            }
            *has_escapes = true;
            rest = rest.get(pos + 2..)?;
        }
    }
    loop {
        let pos = memchr(b'\'', rest)? + 1;
        if rest.get(pos) != Some(&b'\'') {
            return Some(line.len() - rest.len() + pos);
        }
        *has_escapes = true;
        rest = &rest[pos + 1..];
    }
}

fn indentation(line: &[u8]) -> usize {
    // Only spaces count towards indentation. A tab can still separate tokens.
    let mut at = 0;
    while let Some(chunk) = line[at..].first_chunk::<8>() {
        // Little-endian order puts the first source byte in the lowest bits.
        let different = u64::from_le_bytes(*chunk) ^ u64::from_le_bytes([b' '; 8]);
        if different != 0 {
            return at + different.trailing_zeros() as usize / 8;
        }
        at += 8;
    }
    while line.get(at) == Some(&b' ') {
        at += 1;
    }
    at
}

fn skip_space(line: &[u8], mut at: usize) -> usize {
    while matches!(line.get(at), Some(b' ' | b'\t')) {
        at += 1;
    }
    at
}

fn trimmed_end(line: &[u8], start: usize, mut end: usize) -> usize {
    while end > start && matches!(line[end - 1], b' ' | b'\t') {
        end -= 1;
    }
    end
}

// Keep the width visible to the compiler for the one- and three-byte markers.
fn has_indicator<const N: usize>(line: &[u8], at: usize, indicator: &[u8; N]) -> bool {
    line.get(at..at + N) == Some(indicator) && separated(line, at + N, false)
}

const FLOW_DELIMITERS: &[u8] = b",[]{}";

fn flow_delimiter(b: u8) -> bool {
    FLOW_DELIMITERS.contains(&b)
}

fn separated(line: &[u8], at: usize, flow: bool) -> bool {
    line.get(at)
        .is_none_or(|&next| next.is_ascii_whitespace() || (flow && flow_delimiter(next)))
}

fn mapping_separator(line: &[u8], at: usize, flow: bool) -> bool {
    line.get(at) == Some(&b':') && separated(line, at + 1, flow)
}

fn plain_end(line: &[u8], start: usize, flow: bool) -> ScalarLine {
    const FLOW_STOPS: AsciiByteSet = AsciiByteSet::new(FLOW_DELIMITERS).with_bytes(b":#");
    let mut at = start;
    let stop = loop {
        let rest = &line[at..];
        let candidate = if flow {
            FLOW_STOPS.find(rest)
        } else {
            memchr2(b':', b'#', rest)
        };
        let Some(offset) = candidate else {
            break line.len();
        };
        at += offset;
        // A colon or hash inside a scalar may be part of its spelling.
        match line[at] {
            b':' if !separated(line, at + 1, flow) => at += 1,
            b'#' if at > start && !line[at - 1].is_ascii_whitespace() => at += 1,
            _ => break at,
        }
    };
    ScalarLine {
        end: trimmed_end(line, start, stop),
        stop,
    }
}
