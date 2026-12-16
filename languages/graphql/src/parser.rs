//! Source-backed GraphQL syntax events.
//!
//! [`parse`] recognizes executable documents and type system definitions
//! as it emits events. It preserves spelling, comments and commas, skips whitespace
//! and the BOM, and recovers from incomplete input. Beyond 128 nested groups
//! it scans to the matching delimiter without tracking inner roles. Diagnostics
//! are best effort. The parser leaves strings encoded and names unresolved.
//!
//! ```
//! use lumink_language_graphql::parser::{Event, EventKind, SyntaxKind, parse};
//!
//! let source = "{ alias: field }";
//! parse(source, &mut |event: Event| {
//!     if let EventKind::Token { owner, .. } = event.kind
//!         && owner.parent == Some(SyntaxKind::Alias)
//!     {
//!         assert_eq!(event.text(source), "alias");
//!     }
//! }).unwrap();
//! ```

mod grammar;
mod lexer;
mod recovery;
mod syntax;

use lumink_core::ByteRange;

use crate::GraphqlError;
pub use crate::{vscode::VscodeScopes, zed::ZedCaptures};
pub use syntax::{Owner, Region, SyntaxKind};

/// One event at a half-open UTF-8 byte range of the original input.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event {
    pub kind: EventKind,
    pub range: ByteRange,
}

impl Event {
    /// Borrow the spelling from the document passed to [`parse`].
    #[must_use]
    pub fn text(self, source: &str) -> &str {
        &source[self.range.start as usize..self.range.end as usize]
    }
}

/// Nonempty tokens are disjoint and ordered. Paired, zero-width boundaries
/// include the delimiters in a region. A list type also includes a trailing
/// non-null marker. Recovery closes incomplete regions at their last token.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventKind {
    Start(Region),
    End(Region),
    /// A source token and the enclosing roles needed for highlighting.
    Token {
        kind: SyntaxKind,
        owner: Owner,
    },
    /// A missing token or a malformed portion of the document. Parsing
    /// continues. Invalid source tokens also have kind `SyntaxKind::Error`.
    Error(ErrorKind),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ErrorKind {
    Unexpected,
    Expected(SyntaxKind),
    InvalidNumber,
    InvalidString,
    NestingLimit,
}

/// Receives syntax synchronously, including any errors.
pub trait EventSink {
    fn emit(&mut self, event: Event);
}

impl<F: FnMut(Event)> EventSink for F {
    #[inline]
    fn emit(&mut self, event: Event) {
        self(event);
    }
}

/// Parse one document, emitting each event synchronously in source order.
/// A syntax error is an event, so the rest of the document can still be highlighted.
///
/// # Errors
///
/// Returns [`GraphqlError::SourceTooLarge`] before the first event if the
/// source cannot be addressed with 32-bit byte offsets.
pub fn parse(source: &str, sink: &mut impl EventSink) -> Result<(), GraphqlError> {
    u32::try_from(source.len()).map_err(|_| GraphqlError::SourceTooLarge)?;
    grammar::document(source, sink);
    Ok(())
}
