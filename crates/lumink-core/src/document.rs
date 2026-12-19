//! Order language output for composition and check the adapter contract in debug builds.

#[cfg(debug_assertions)]
mod validate;

use std::{cmp::Reverse, error::Error, fmt};

use crate::{
    Capture, EmbeddedRegion, Language, LanguageMetadata, LanguageOutput, Mode, SemanticToken,
    SyntaxMode, TokenStreams, VscodeSyntax,
};

/// Source-ordered streams tied to their original source and language metadata.
#[derive(Debug)]
pub struct TokenizedDocument<'source> {
    source: &'source str,
    metadata: &'static LanguageMetadata,
    mode: Mode,
    streams: TokenStreams,
}

impl<'source> TokenizedDocument<'source> {
    pub fn source(&self) -> &'source str {
        self.source
    }

    pub fn metadata(&self) -> &'static LanguageMetadata {
        self.metadata
    }

    /// Report the requested mode even when a combined document has no semantic
    /// tokens. Independent semantic export always reports SemanticOnly.
    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn captures(&self) -> Option<&[Capture]> {
        match &self.streams {
            TokenStreams::Zed { captures, .. } => Some(captures),
            TokenStreams::SemanticOnly { .. } | TokenStreams::Vscode { .. } => None,
        }
    }

    /// Semantic-only documents have no syntax mode.
    pub fn syntax_mode(&self) -> Option<SyntaxMode> {
        match self.streams {
            TokenStreams::Zed { .. } => Some(SyntaxMode::Zed),
            TokenStreams::Vscode { .. } => Some(SyntaxMode::Vscode),
            TokenStreams::SemanticOnly { .. } => None,
        }
    }

    pub fn vscode_syntax(&self) -> Option<&VscodeSyntax> {
        match &self.streams {
            TokenStreams::Vscode { syntax, .. } => Some(syntax),
            _ => None,
        }
    }

    pub fn semantic_tokens(&self) -> &[SemanticToken] {
        match &self.streams {
            TokenStreams::Zed { semantic, .. }
            | TokenStreams::Vscode { semantic, .. }
            | TokenStreams::SemanticOnly { semantic } => semantic,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InvalidOutput {
    SourceTooLarge,
    UnsupportedMode(Mode),
    WrongOutputMode {
        requested: Mode,
        returned: Mode,
    },
    UnsupportedSyntax(SyntaxMode),
    WrongSyntax {
        requested: SyntaxMode,
        returned: SyntaxMode,
    },
    VscodeLayer(usize),
    VscodeRun(usize),
    VscodeOverlap(usize),
    TooManyModifiers,
    CaptureRange(usize),
    CaptureId(usize),
    SemanticRange(usize),
    SemanticType(usize),
    SemanticModifiers(usize),
    EmbeddedRange(usize),
    EmbeddedOverlap(usize),
}

impl fmt::Display for InvalidOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::SourceTooLarge => f.write_str("source exceeds the u32 byte range"),
            Self::UnsupportedMode(mode) => write!(f, "language does not support {mode:?}"),
            Self::WrongOutputMode {
                requested,
                returned,
            } => {
                write!(f, "language returned {returned:?} for {requested:?}")
            }
            Self::UnsupportedSyntax(mode) => write!(f, "language does not support {mode:?} syntax"),
            Self::WrongSyntax {
                requested,
                returned,
            } => write!(f, "language returned {returned:?} syntax for {requested:?}"),
            Self::VscodeLayer(i) => {
                write!(f, "invalid range, order or nesting for syntax layer {i}")
            }
            Self::VscodeRun(i) => {
                write!(f, "invalid range or empty scope stack for syntax run {i}")
            }
            Self::VscodeOverlap(i) => write!(f, "syntax run {i} overlaps its predecessor"),
            Self::TooManyModifiers => f.write_str("legend has more than 32 modifiers"),
            Self::CaptureRange(i) => write!(f, "invalid byte range for capture {i}"),
            Self::CaptureId(i) => write!(f, "unknown style name index for capture {i}"),
            Self::SemanticRange(i) => write!(f, "invalid byte range for semantic token {i}"),
            Self::SemanticType(i) => write!(f, "unknown type index for semantic token {i}"),
            Self::SemanticModifiers(i) => write!(f, "unknown modifier bits for semantic token {i}"),
            Self::EmbeddedRange(i) => write!(f, "invalid or non-shrinking embedded region {i}"),
            Self::EmbeddedOverlap(i) => write!(f, "embedded region {i} overlaps its predecessor"),
        }
    }
}

impl Error for InvalidOutput {}

#[derive(Debug)]
pub enum TokenizeError<E> {
    Language(E),
    Invalid(InvalidOutput),
}

impl<E: fmt::Display> fmt::Display for TokenizeError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Language(error) => write!(f, "language failed to collect tokens: {error}"),
            Self::Invalid(error) => error.fmt(f),
        }
    }
}

impl<E: Error + 'static> Error for TokenizeError<E> {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Language(error) => Some(error),
            Self::Invalid(error) => Some(error),
        }
    }
}

/// Collect and order Zed tokens. See [`Language`] for output requirements.
pub fn tokenize<'source, L: Language + ?Sized>(
    language: &mut L,
    source: &'source str,
    mode: Mode,
) -> Result<TokenizedDocument<'source>, TokenizeError<L::Error>> {
    tokenize_with_syntax(language, source, mode, SyntaxMode::Zed)
}

/// Collect and order the semantic stream for a source document.
///
/// [`Language::collect_semantic_tokens`] defaults to [`Mode::SemanticOnly`] when
/// the language advertises it and otherwise uses [`Mode::Combined`]. The document
/// carries only semantic tokens, which can be a sparse editor overlay even for
/// a language that supports only combined coloring.
///
/// # Errors
///
/// [`TokenizeError::Language`] wraps the original collection error, including
/// failures while collecting combined syntax. With debug assertions enabled,
/// the core reports adapter contract violations as [`TokenizeError::Invalid`].
pub fn tokenize_semantic<'source, L: Language + ?Sized>(
    language: &mut L,
    source: &'source str,
) -> Result<TokenizedDocument<'source>, TokenizeError<L::Error>> {
    Collection::semantic(language.metadata())
        .map_err(TokenizeError::Invalid)?
        .collect(language, source)
}

/// Select a syntax vocabulary. Semantic-only collection skips syntax.
pub fn tokenize_with_syntax<'source, L: Language + ?Sized>(
    language: &mut L,
    source: &'source str,
    mode: Mode,
    syntax: SyntaxMode,
) -> Result<TokenizedDocument<'source>, TokenizeError<L::Error>> {
    Collection::highlighting(language.metadata(), mode, syntax)
        .map_err(TokenizeError::Invalid)?
        .collect(language, source)
}

/// A request over one frozen language vocabulary. Both the public
/// token functions and the highlighter construct documents through this path.
pub(crate) struct Collection {
    metadata: &'static LanguageMetadata,
    request: Request,
}

#[derive(Clone, Copy)]
enum Request {
    Highlight(Mode, SyntaxMode),
    SemanticExport,
}

impl Collection {
    pub(crate) fn highlighting(
        metadata: &'static LanguageMetadata,
        mode: Mode,
        syntax: SyntaxMode,
    ) -> Result<Self, InvalidOutput> {
        #[cfg(debug_assertions)]
        validate::metadata(metadata)?;
        if !metadata.modes.contains(&mode) {
            return Err(InvalidOutput::UnsupportedMode(mode));
        }
        Ok(Self {
            metadata,
            request: Request::Highlight(mode, syntax),
        })
    }

    fn semantic(metadata: &'static LanguageMetadata) -> Result<Self, InvalidOutput> {
        #[cfg(debug_assertions)]
        validate::metadata(metadata)?;
        Ok(Self {
            metadata,
            request: Request::SemanticExport,
        })
    }

    pub(crate) fn metadata(&self) -> &'static LanguageMetadata {
        self.metadata
    }

    pub(crate) fn collect<'source, L: Language + ?Sized>(
        &self,
        language: &mut L,
        source: &'source str,
    ) -> Result<TokenizedDocument<'source>, TokenizeError<L::Error>> {
        #[cfg(debug_assertions)]
        validate::source(source).map_err(TokenizeError::Invalid)?;
        let streams = match self.request {
            Request::Highlight(Mode::SemanticOnly, _) => {
                language.collect_tokens(source, Mode::SemanticOnly)
            }
            Request::Highlight(mode, SyntaxMode::Zed) => language.collect_tokens(source, mode),
            Request::Highlight(mode, SyntaxMode::Vscode) => language
                .collect_vscode_tokens(source, mode)
                .ok_or(TokenizeError::Invalid(InvalidOutput::UnsupportedSyntax(
                    SyntaxMode::Vscode,
                )))?,
            Request::SemanticExport => language
                .collect_semantic_tokens(source)
                .map(|semantic| TokenStreams::SemanticOnly { semantic }),
        };
        self.finish(source, streams.map_err(TokenizeError::Language)?)
            .map_err(TokenizeError::Invalid)
    }

    pub(crate) fn collect_with_regions<'source, L: Language + ?Sized>(
        &self,
        language: &mut L,
        source: &'source str,
    ) -> Result<(TokenizedDocument<'source>, Vec<EmbeddedRegion<'source>>), TokenizeError<L::Error>>
    {
        #[cfg(debug_assertions)]
        validate::source(source).map_err(TokenizeError::Invalid)?;
        let Request::Highlight(mode, syntax) = self.request else {
            return self
                .collect(language, source)
                .map(|tokens| (tokens, Vec::new()));
        };
        let Some(output) = language.collect_embedded_tokens(source, mode, syntax) else {
            return self
                .collect(language, source)
                .map(|tokens| (tokens, Vec::new()));
        };
        let LanguageOutput {
            tokens,
            mut embedded,
        } = output.map_err(TokenizeError::Language)?;
        let document = self
            .finish(source, tokens)
            .map_err(TokenizeError::Invalid)?;
        #[cfg(debug_assertions)]
        validate::regions(source, &embedded).map_err(TokenizeError::Invalid)?;
        order_by(&mut embedded, |region| region.range.start);
        #[cfg(debug_assertions)]
        validate::disjoint(&embedded).map_err(TokenizeError::Invalid)?;
        Ok((document, embedded))
    }

    fn finish<'source>(
        &self,
        source: &'source str,
        streams: TokenStreams,
    ) -> Result<TokenizedDocument<'source>, InvalidOutput> {
        let mut document = TokenizedDocument {
            source,
            metadata: self.metadata,
            mode: match self.request {
                Request::Highlight(mode, _) => mode,
                Request::SemanticExport => Mode::SemanticOnly,
            },
            streams,
        };
        #[cfg(debug_assertions)]
        validate::streams(self.request, &document)?;

        let semantic = match &mut document.streams {
            TokenStreams::Zed { captures, semantic } => {
                order_by(captures, |c| (c.range.start, Reverse(c.range.end)));
                semantic
            }
            TokenStreams::Vscode { semantic, .. } | TokenStreams::SemanticOnly { semantic } => {
                semantic
            }
        };
        order_by(semantic, |token| token.range.start);
        Ok(document)
    }
}

// Equal keys retain emission order, which determines precedence during composition.
fn order_by<T, K: Ord>(items: &mut [T], key: impl Fn(&T) -> K) {
    if !items.is_sorted_by_key(&key) {
        items.sort_by_key(key);
    }
}
