//! Serialize one composition for different display targets.

use crate::{Style, StyledSpan};

mod ansi;
mod html;
mod text;

pub use ansi::render_ansi;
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
