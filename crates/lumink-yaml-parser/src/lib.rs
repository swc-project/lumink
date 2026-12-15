//! A lightweight, SAX-style, event-driven YAML parser.
//!
//! [`parse`] walks a complete UTF-8 string and calls an [`EventSink`] as
//! scalars and structural boundaries become known. The parser builds no
//! syntax tree and does not resolve tags or decode scalar values.
//!
//! Parsing is tolerant of incomplete documents. A closing flow delimiter
//! closes the innermost flow collection, even on a mismatch. Open collections
//! close at a document marker or end of input. Receiving events does not
//! imply that the source is valid YAML.
//!
//! ```
//! use lumink_yaml_parser::{Event, EventKind, parse};
//!
//! let source = "items: [tea, coffee]\n";
//! let mut values = Vec::new();
//! parse(source, &mut |event: Event| {
//!     if matches!(event.kind, EventKind::Scalar(_)) && !event.is_key {
//!         values.push(event.text(source));
//!     }
//! });
//! assert_eq!(values, ["tea", "coffee"]);
//! ```

use std::range::Range;

mod parser;

pub use parser::parse;

/// Receives events synchronously in source order. Closures can also be sinks.
pub trait EventSink {
    fn emit(&mut self, event: Event);
}

impl<F: FnMut(Event)> EventSink for F {
    fn emit(&mut self, event: Event) {
        self(event);
    }
}

/// A syntax event in the original document.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event {
    pub kind: EventKind,
    /// Half-open UTF-8 byte offsets. Implicit collection boundaries and
    /// empty block bodies may have zero width. Intervening whitespace stays
    /// in the source and can be read between consecutive ranges.
    pub range: Range<u32>,
    /// Whether the parser recognized this node as a key when it began.
    /// Children retain their roles inside a collection key. For implicit
    /// pairs in flow sequences, a later colon can establish a key after
    /// the node was emitted. The separator is always a separate event.
    pub is_key: bool,
}

impl Event {
    /// Borrow the original spelling from the source passed to [`parse`].
    #[must_use]
    pub fn text<'a>(&self, source: &'a str) -> &'a str {
        &source[self.range.start as usize..self.range.end as usize]
    }
}

/// YAML syntax in source order, including comments and explicit indicators.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventKind {
    Directive,
    /// An explicit `---` marker.
    DocumentStart,
    /// An explicit `...` marker.
    DocumentEnd,
    CollectionStart {
        kind: CollectionKind,
        style: CollectionStyle,
    },
    /// The closing delimiter in flow style, or an empty range for a
    /// dedent, implicit end or recovery boundary.
    CollectionEnd,
    /// A block sequence's `-` indicator.
    SequenceEntry,
    /// An explicit `?` indicator.
    MappingKey,
    /// A `:` separator.
    MappingValue,
    /// A comma inside a flow collection.
    FlowEntry,
    Scalar(Scalar),
    /// The `|` or `>` indicator and any indentation or chomping modifiers.
    BlockHeader,
    /// Raw content, including indentation and original line endings.
    BlockBody(BlockBody),
    Anchor,
    Alias,
    Tag,
    Comment,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CollectionKind {
    Mapping,
    Sequence,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CollectionStyle {
    Block,
    Flow,
}

/// An inline scalar, including its original quoting style.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Scalar {
    pub style: ScalarStyle,
    /// The source range contains a physical CR or LF, including during recovery.
    pub multiline: bool,
    /// The spelling contains a doubled single quote or a double-quoted
    /// backslash. The following escape may be invalid or incomplete.
    pub has_escapes: bool,
}

/// Inline scalar syntax. A scalar can continue across physical lines.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScalarStyle {
    Plain,
    SingleQuoted,
    DoubleQuoted,
}

/// Indentation resolved from the header, parent column and body lines.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BlockBody {
    pub content_indent: u32,
    pub explicit_indent: bool,
}

#[cfg(test)]
mod tests;
