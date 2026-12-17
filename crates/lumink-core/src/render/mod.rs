//! Serialize streamed or stored spans for different display targets.

use std::ops::Range;

use crate::{Style, StyledSpan};

mod ansi;
mod html;
mod text;

pub(crate) use ansi::ansi_from_tokens;
pub use ansi::render_ansi;
pub(crate) use html::HtmlRenderer;
pub use html::render_html;

/// A composition tied to its source. Construct it with
/// [`PreparedTheme::compose_document`](crate::PreparedTheme::compose_document).
#[derive(Debug)]
pub struct StyledDocument<'source> {
    pub(crate) source: &'source str,
    pub(crate) base: Style,
    pub(crate) spans: Vec<StyledSpan>,
}

impl StyledDocument<'_> {
    /// The theme's default text color, as RGBA.
    pub fn foreground(&self) -> Option<[u8; 4]> {
        self.base.foreground
    }

    /// The theme's default document background, even for an overlay.
    pub fn background(&self) -> Option<[u8; 4]> {
        self.base.background
    }

    /// Styled spans in source order, without overlapping ranges.
    pub fn spans(&self) -> &[StyledSpan] {
        &self.spans
    }
}

// Cache ranges in this output, so growing the string never invalidates them.
// RGB selects a slot. Only an exact key match can reuse its contents.
#[derive(Default)]
struct ColorCache<K> {
    slots: [Option<(K, Range<usize>)>; 16],
}

impl<K: Eq> ColorCache<K> {
    fn append(
        &mut self,
        output: &mut String,
        [r, g, b]: [u8; 3],
        key: K,
        write: impl FnOnce(&mut String),
    ) -> bool {
        let slot = &mut self.slots[usize::from(r ^ g ^ b) % self.slots.len()];
        let start = output.len();
        if let Some((cached, range)) = slot
            && *cached == key
        {
            output.extend_from_within(range.clone());
        } else {
            write(output);
            *slot = Some((key, start..output.len()));
        }
        output.len() != start
    }
}
