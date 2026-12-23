/// A half-open range of UTF-8 byte offsets in the original source.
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

/// When semantic tokens overlap, the latest start wins. Ties favor the
/// shorter range, then the token emitted last.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SemanticToken {
    pub range: ByteRange,
    pub kind: TokenTypeId,
    pub modifiers: u32,
}

/// Which token streams to collect for coloring.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Mode {
    /// Skip semantic analysis and return an empty semantic stream.
    #[default]
    SyntaxOnly,
    /// Use syntax as the base and overlay semantic styles.
    Combined,
    /// Use only semantic tokens for coloring.
    SemanticOnly,
}

/// Raw output from a [`crate::Language`]. Even in [`Mode::Combined`] the
/// semantic stream can be empty. Check [`crate::TokenizedDocument::mode`]
/// to distinguish it from syntax-only output.
#[derive(Debug)]
pub enum TokenStreams {
    Zed {
        /// See [`crate::Language::collect_tokens`] for ordering and precedence.
        captures: Vec<Capture>,
        semantic: Vec<SemanticToken>,
    },
    /// TextMate scope stacks in source order.
    Vscode {
        syntax: crate::VscodeSyntax,
        semantic: Vec<SemanticToken>,
    },
    SemanticOnly {
        semantic: Vec<SemanticToken>,
    },
}

impl TokenStreams {
    pub fn into_semantic_tokens(self) -> Vec<SemanticToken> {
        match self {
            Self::Zed { semantic, .. }
            | Self::Vscode { semantic, .. }
            | Self::SemanticOnly { semantic } => semantic,
        }
    }
}
