//! Native token streams, theme composition, rendering, and LSP encoding.

mod compose;
mod document;
mod embedded;
mod encode;
mod highlight;
mod language;
mod portable;
mod render;
mod style;
mod syntax;
mod theme;
mod tokens;

pub use compose::{StyledSpan, compose};
pub use document::{
    InvalidOutput, TokenizeError, TokenizedDocument, tokenize, tokenize_semantic,
    tokenize_with_syntax,
};
pub use embedded::{EmbeddedDocument, EmbeddedError, EmbeddedHighlighter, EmbeddedLayer};
pub use encode::{EncodeError, PositionEncoding, encode_semantic_tokens};
pub use highlight::{HighlightedDocument, Highlighter};
pub use language::{
    EmbeddedRegion, Language, LanguageMetadata, LanguageOutput, Legend, SemanticFallback,
};
pub use portable::{Selector, Theme, ThemeError, VscodeSelector, validate_syntax_selector};
pub use render::{StyledDocument, render_ansi, render_html};
pub use style::{ColorPatch, Style, StylePatch};
pub use syntax::{
    LayerBuilder, ScopeSequence, ScopeStack, ScopeVocabulary, SyntaxMode, VscodeSyntax,
    VscodeSyntaxBuilder,
};
pub use theme::{MetadataMismatch, PreparedTheme};
pub use tokens::{ByteRange, Capture, CaptureId, Mode, SemanticToken, TokenStreams, TokenTypeId};
