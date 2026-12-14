//! Validate and normalize language output before it is styled.

use std::{cmp::Reverse, error::Error, fmt};

use crate::{
    ByteRange, Capture, EmbeddedRegion, Language, LanguageMetadata, LanguageOutput, Mode,
    SemanticToken, SyntaxMode, TokenStreams, VscodeSyntax,
};

/// Validated streams, tied to their original source and language metadata.
#[derive(Debug)]
pub struct TokenizedDocument<'source> {
    source: &'source str,
    metadata: &'static LanguageMetadata,
    streams: TokenStreams,
}

impl<'source> TokenizedDocument<'source> {
    pub fn source(&self) -> &'source str {
        self.source
    }

    pub fn metadata(&self) -> &'static LanguageMetadata {
        self.metadata
    }

    /// Report the streams carried by this document. Semantic-only collection
    /// reports `SemanticOnly`; the language's coloring capabilities remain in
    /// [`LanguageMetadata::modes`].
    pub fn mode(&self) -> Mode {
        match self.streams {
            TokenStreams::Zed { .. } | TokenStreams::Vscode { .. } => Mode::Combined,
            TokenStreams::SemanticOnly { .. } => Mode::SemanticOnly,
        }
    }

    pub fn captures(&self) -> Option<&[Capture]> {
        match &self.streams {
            TokenStreams::Zed { captures, .. } => Some(captures),
            TokenStreams::SemanticOnly { .. } | TokenStreams::Vscode { .. } => None,
        }
    }

    /// Semantic-only documents carry only semantics and have no syntax mode.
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
            Self::VscodeLayer(i) => write!(f, "invalid byte range for syntax layer {i}"),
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

/// Collect tokens once and enforce the stream contract before composition.
pub fn tokenize<'source, L: Language + ?Sized>(
    language: &mut L,
    source: &'source str,
    mode: Mode,
) -> Result<TokenizedDocument<'source>, TokenizeError<L::Error>> {
    tokenize_with_syntax(language, source, mode, SyntaxMode::Zed)
}

/// Collect and validate the semantic stream for a source document.
///
/// [`Language::collect_semantic_tokens`] defaults to [`Mode::SemanticOnly`] when
/// the language advertises it and otherwise uses [`Mode::Combined`]. The document
/// carries only semantic tokens, which can be a sparse editor overlay even for
/// a language that supports only combined coloring.
///
/// # Errors
///
/// [`TokenizeError::Language`] wraps the original collection error, including
/// failures while collecting combined syntax. The core reports oversized input,
/// invalid metadata, or invalid semantic tokens as [`TokenizeError::Invalid`].
pub fn tokenize_semantic<'source, L: Language + ?Sized>(
    language: &mut L,
    source: &'source str,
) -> Result<TokenizedDocument<'source>, TokenizeError<L::Error>> {
    Collection::semantic(language.metadata())
        .map_err(TokenizeError::Invalid)?
        .collect(language, source)
}

/// Select a combined syntax vocabulary. Semantic-only collection skips syntax.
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

/// A validated request over one frozen language vocabulary. Both the public
/// token functions and the highlighter construct documents through this path.
pub(crate) struct Collection {
    metadata: &'static LanguageMetadata,
    request: Request,
}

#[derive(Clone, Copy)]
enum Request {
    Combined(SyntaxMode),
    SemanticOnly,
    SemanticExport,
}

impl Collection {
    pub(crate) fn highlighting(
        metadata: &'static LanguageMetadata,
        mode: Mode,
        syntax: SyntaxMode,
    ) -> Result<Self, InvalidOutput> {
        validate_metadata(metadata)?;
        if !metadata.modes.contains(&mode) {
            return Err(InvalidOutput::UnsupportedMode(mode));
        }
        Ok(Self {
            metadata,
            request: match mode {
                Mode::Combined => Request::Combined(syntax),
                Mode::SemanticOnly => Request::SemanticOnly,
            },
        })
    }

    fn semantic(metadata: &'static LanguageMetadata) -> Result<Self, InvalidOutput> {
        validate_metadata(metadata)?;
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
        u32::try_from(source.len())
            .map_err(|_| TokenizeError::Invalid(InvalidOutput::SourceTooLarge))?;
        let (streams, mode, syntax) = match self.request {
            Request::Combined(SyntaxMode::Vscode) => (
                language
                    .collect_vscode_tokens(source)
                    .ok_or(TokenizeError::Invalid(InvalidOutput::UnsupportedSyntax(
                        SyntaxMode::Vscode,
                    )))?,
                Mode::Combined,
                Some(SyntaxMode::Vscode),
            ),
            Request::Combined(SyntaxMode::Zed) => (
                language.collect_tokens(source, Mode::Combined),
                Mode::Combined,
                Some(SyntaxMode::Zed),
            ),
            Request::SemanticOnly => (
                language.collect_tokens(source, Mode::SemanticOnly),
                Mode::SemanticOnly,
                None,
            ),
            Request::SemanticExport => (
                language
                    .collect_semantic_tokens(source)
                    .map(|semantic| TokenStreams::SemanticOnly { semantic }),
                Mode::SemanticOnly,
                None,
            ),
        };
        self.validate(
            source,
            streams.map_err(TokenizeError::Language)?,
            mode,
            syntax,
        )
        .map_err(TokenizeError::Invalid)
    }

    pub(crate) fn collect_with_regions<'source, L: Language + ?Sized>(
        &self,
        language: &mut L,
        source: &'source str,
    ) -> Result<(TokenizedDocument<'source>, Vec<EmbeddedRegion<'source>>), TokenizeError<L::Error>>
    {
        u32::try_from(source.len())
            .map_err(|_| TokenizeError::Invalid(InvalidOutput::SourceTooLarge))?;
        let (mode, syntax) = match self.request {
            Request::Combined(syntax) => (Mode::Combined, syntax),
            Request::SemanticOnly => (Mode::SemanticOnly, SyntaxMode::Zed),
            Request::SemanticExport => {
                return self
                    .collect(language, source)
                    .map(|tokens| (tokens, Vec::new()));
            }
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
            .validate(
                source,
                tokens,
                mode,
                (mode == Mode::Combined).then_some(syntax),
            )
            .map_err(TokenizeError::Invalid)?;
        normalize_regions(source, &mut embedded).map_err(TokenizeError::Invalid)?;
        Ok((document, embedded))
    }

    fn validate<'source>(
        &self,
        source: &'source str,
        streams: TokenStreams,
        mode: Mode,
        syntax: Option<SyntaxMode>,
    ) -> Result<TokenizedDocument<'source>, InvalidOutput> {
        let mut document = TokenizedDocument {
            source,
            metadata: self.metadata,
            streams,
        };
        let returned = document.mode();
        if returned != mode {
            return Err(InvalidOutput::WrongOutputMode {
                requested: mode,
                returned,
            });
        }
        if let (Some(requested), Some(returned)) = (syntax, document.syntax_mode())
            && returned != requested
        {
            return Err(InvalidOutput::WrongSyntax {
                requested,
                returned,
            });
        }
        normalize(&mut document)?;
        Ok(document)
    }
}

fn normalize_regions(
    source: &str,
    regions: &mut [EmbeddedRegion<'_>],
) -> Result<(), InvalidOutput> {
    for (index, region) in regions.iter().enumerate() {
        let range = &region.range;
        if range.start > range.end
            || !source.is_char_boundary(range.start as usize)
            || !source.is_char_boundary(range.end as usize)
            || (!range.is_empty() && range.end - range.start == source.len() as u32)
        {
            return Err(InvalidOutput::EmbeddedRange(index));
        }
    }
    if !regions.is_sorted_by_key(|region| region.range.start) {
        regions.sort_by_key(|region| region.range.start);
    }
    let mut previous_end = 0;
    for (index, region) in regions
        .iter()
        .enumerate()
        .filter(|(_, region)| !region.range.is_empty())
    {
        if region.range.start < previous_end {
            return Err(InvalidOutput::EmbeddedOverlap(index));
        }
        previous_end = region.range.end;
    }
    Ok(())
}

fn validate_metadata(metadata: &LanguageMetadata) -> Result<(), InvalidOutput> {
    if metadata.legend.token_modifiers.len() > u32::BITS as usize {
        return Err(InvalidOutput::TooManyModifiers);
    }
    Ok(())
}

fn normalize(document: &mut TokenizedDocument<'_>) -> Result<(), InvalidOutput> {
    let valid = |range: &ByteRange| {
        !range.is_empty()
            && document.source.is_char_boundary(range.start as usize)
            && document.source.is_char_boundary(range.end as usize)
    };

    let semantic = match &mut document.streams {
        TokenStreams::Zed { captures, semantic } => {
            for (index, capture) in captures.iter().enumerate() {
                if !valid(&capture.range) {
                    return Err(InvalidOutput::CaptureRange(index));
                }
                if capture.kind.0 as usize >= document.metadata.capture_names.len() {
                    return Err(InvalidOutput::CaptureId(index));
                }
            }
            let order = |capture: &Capture| (capture.range.start, Reverse(capture.range.end));
            if !captures.iter().is_sorted_by_key(order) {
                captures.sort_by_key(order);
            }
            semantic
        }
        TokenStreams::Vscode { syntax, semantic } => {
            syntax.validate(valid)?;
            semantic
        }
        TokenStreams::SemanticOnly { semantic } => semantic,
    };

    let legend = &document.metadata.legend;
    let mask = u32::MAX
        .checked_shl(legend.token_modifiers.len() as u32)
        .unwrap_or(0);
    for (index, token) in semantic.iter().enumerate() {
        if !valid(&token.range) {
            return Err(InvalidOutput::SemanticRange(index));
        }
        if token.kind.0 as usize >= legend.token_types.len() {
            return Err(InvalidOutput::SemanticType(index));
        }
        if token.modifiers & mask != 0 {
            return Err(InvalidOutput::SemanticModifiers(index));
        }
    }
    if !semantic.iter().is_sorted_by_key(|token| token.range.start) {
        semantic.sort_by_key(|token| token.range.start);
    }
    Ok(())
}
