//! Raw capture and semantic streams in absolute UTF-8 coordinates.

/// A half-open range of bytes in the original UTF-8 source.
///
/// Construct a range with `ByteRange { start, end }` or `ByteRange::from(start..end)`.
pub type ByteRange = std::range::Range<u32>;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct CaptureId(pub u32);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct TokenTypeId(pub u32);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Capture {
    pub range: ByteRange,
    pub kind: CaptureId,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SemanticToken {
    pub range: ByteRange,
    pub kind: TokenTypeId,
    pub modifiers: u32,
}

/// Select which kinds of highlighting the language should compute.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Mode {
    /// Collect only syntax, without running semantic analysis.
    #[default]
    SyntaxOnly,
    /// Use syntax as the base and overlay semantic styles.
    Combined,
    /// Use only semantic tokens for coloring.
    SemanticOnly,
}

/// Unvalidated streams over the exact source passed to the language. Empty
/// vectors are valid. Both syntax vocabularies require an empty semantic
/// stream in [`Mode::SyntaxOnly`]. A combined document may also have no
/// semantic tokens, so callers should use [`crate::TokenizedDocument::mode`].
#[derive(Debug)]
pub enum TokenStreams {
    Zed {
        /// Ordered by increasing start, then decreasing end. Equal ranges
        /// retain their emission order during composition.
        captures: Vec<Capture>,
        semantic: Vec<SemanticToken>,
    },
    /// Native parser-produced TextMate scope stacks.
    Vscode {
        syntax: crate::VscodeSyntax,
        semantic: Vec<SemanticToken>,
    },
    SemanticOnly {
        semantic: Vec<SemanticToken>,
    },
}

impl TokenStreams {
    /// Keep the absolute semantic stream, dropping any syntax output.
    pub fn into_semantic_tokens(self) -> Vec<SemanticToken> {
        match self {
            Self::Zed { semantic, .. }
            | Self::Vscode { semantic, .. }
            | Self::SemanticOnly { semantic } => semantic,
        }
    }
}
