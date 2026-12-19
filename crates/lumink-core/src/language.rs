//! The contract implemented by each supported language.

use crate::{ByteRange, ColorPatch, Mode, SemanticToken, StylePatch, SyntaxMode, TokenStreams};

/// Tokens and direct child regions from one language collection.
#[derive(Debug)]
pub struct LanguageOutput<'source> {
    pub tokens: TokenStreams,
    pub embedded: Vec<EmbeddedRegion<'source>>,
}

/// A directly borrowable child body in the current collection's input.
///
/// IDs use [`LanguageMetadata::language`]. Ranges exclude host delimiters and
/// use absolute UTF-8 byte offsets in this input. Nonempty regions must be
/// smaller than their input, so queued collection always makes progress.
/// Siblings must not overlap. Transformed or discontiguous bodies are deferred.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EmbeddedRegion<'source> {
    pub language_id: &'source str,
    pub range: ByteRange,
}

#[derive(Debug)]
pub struct Legend {
    pub token_types: &'static [&'static str],
    pub token_modifiers: &'static [&'static str],
}

/// A language-owned default over semantic type and modifier names.
/// Named styles use the first exact theme key present; `style` overlays it.
#[derive(Clone, Copy, Debug)]
pub struct SemanticFallback {
    /// Vocabulary used by the ordered style names.
    pub syntax: SyntaxMode,
    pub kind: Option<&'static str>,
    pub modifiers: &'static [&'static str],
    pub styles: &'static [&'static str],
    pub style: StylePatch,
}

impl SemanticFallback {
    pub const fn new(
        kind: Option<&'static str>,
        modifiers: &'static [&'static str],
        styles: &'static [&'static str],
    ) -> Self {
        Self {
            syntax: SyntaxMode::Zed,
            kind,
            modifiers,
            styles,
            style: StylePatch {
                foreground: ColorPatch::Inherit,
                background: ColorPatch::Inherit,
                bold: None,
                italic: None,
                underline: None,
                strikethrough: None,
            },
        }
    }

    /// An extension's ordered TextMate scope probes for a semantic type.
    pub const fn vscode(
        kind: &'static str,
        modifiers: &'static [&'static str],
        scopes: &'static [&'static str],
    ) -> Self {
        Self {
            syntax: SyntaxMode::Vscode,
            ..Self::new(Some(kind), modifiers, scopes)
        }
    }

    pub const fn with_style(mut self, style: StylePatch) -> Self {
        self.style = style;
        self
    }
}

/// Static metadata for one canonical language ID.
#[derive(Debug)]
pub struct LanguageMetadata {
    pub language: &'static str,
    pub capture_names: &'static [&'static str],
    pub legend: Legend,
    pub modes: &'static [Mode],
    /// Applied after shared semantic defaults and before explicit theme rules.
    pub semantic_fallbacks: &'static [SemanticFallback],
}

impl LanguageMetadata {
    /// Declare a language with no additional semantic defaults.
    pub const fn new(
        language: &'static str,
        capture_names: &'static [&'static str],
        legend: Legend,
        modes: &'static [Mode],
    ) -> Self {
        Self {
            language,
            capture_names,
            legend,
            modes,
            semantic_fallbacks: &[],
        }
    }

    pub const fn with_semantic_fallbacks(mut self, rules: &'static [SemanticFallback]) -> Self {
        self.semantic_fallbacks = rules;
        self
    }
}

/// Collect tokens for the supplied UTF-8 source. The source length must fit
/// u32. Token ranges must be nonempty and lie on character boundaries within
/// this source. IDs and modifier bits must refer to the declared metadata.
/// The legend may declare up to 32 modifiers. The returned streams must
/// match the requested mode and syntax.
///
/// With debug assertions enabled, the core checks this contract and reports
/// [`crate::InvalidOutput`]. Other builds trust the implementation. Invalid
/// output can produce incorrect highlighting or panic during composition,
/// rendering or encoding.
pub trait Language {
    type Error;

    fn metadata(&self) -> &'static LanguageMetadata;

    /// Project tokens in absolute UTF-8 coordinates. Emit Zed captures in
    /// source order, longest first at a shared start. Identical ranges keep
    /// emission order, with later captures taking precedence. Captures may
    /// cross. Semantic tokens may arrive in any order.
    /// Preserve the semantic type and modifier indices declared in the Legend.
    /// SyntaxOnly must skip semantic analysis and return an empty semantic vector.
    fn collect_tokens(&mut self, source: &str, mode: Mode) -> Result<TokenStreams, Self::Error>;

    /// Collect semantics independently of semantic-only coloring support.
    ///
    /// The default calls [`Self::collect_tokens`] once, choosing [`Mode::SemanticOnly`]
    /// if it is listed in [`LanguageMetadata::modes`] and [`Mode::Combined`]
    /// otherwise. On success it keeps only the semantic stream. Override this
    /// method to skip syntax collection when the language has a semantic-only path.
    ///
    /// # Errors
    ///
    /// The default propagates the selected collector's error directly, including
    /// errors from syntax collection in combined mode.
    fn collect_semantic_tokens(&mut self, source: &str) -> Result<Vec<SemanticToken>, Self::Error> {
        let mode = if self.metadata().modes.contains(&Mode::SemanticOnly) {
            Mode::SemanticOnly
        } else {
            Mode::Combined
        };
        self.collect_tokens(source, mode)
            .map(TokenStreams::into_semantic_tokens)
    }

    /// Collect native TextMate scope stacks for SyntaxOnly or Combined.
    /// Only Combined includes the same semantic stream as the Zed projection.
    /// Return None if this vocabulary is not implemented. SemanticOnly requests
    /// always use collect_tokens, independently of the theme.
    fn collect_vscode_tokens(
        &mut self,
        _source: &str,
        _mode: Mode,
    ) -> Option<Result<TokenStreams, Self::Error>> {
        None
    }

    /// Collect tokens and direct embedded bodies without invoking child languages.
    ///
    /// Only the opt-in embedded highlighter calls this hook. Return `None`
    /// before parsing when no specialized path exists; the caller then uses
    /// the ordinary token entry point once. Hosts override this to derive both
    /// outputs from the same parse. Semantic-only collection ignores `syntax`.
    ///
    /// For the same source, mode, and syntax vocabulary, return the same host
    /// token streams as ordinary collection, including tokens that overlap child
    /// bodies. With the same host theme, ordinary styles apply outside selected
    /// child bodies. Each selected child supplies the styles for its body.
    ///
    /// For a given source and mode, each direct child's language ID and
    /// UTF-8 byte range in that source must match across Zed and TextMate.
    fn collect_embedded_tokens<'source>(
        &mut self,
        _source: &'source str,
        _mode: Mode,
        _syntax: SyntaxMode,
    ) -> Option<Result<LanguageOutput<'source>, Self::Error>> {
        None
    }
}

impl<L: Language + ?Sized> Language for &mut L {
    type Error = L::Error;

    fn metadata(&self) -> &'static LanguageMetadata {
        (**self).metadata()
    }

    fn collect_tokens(&mut self, source: &str, mode: Mode) -> Result<TokenStreams, Self::Error> {
        (**self).collect_tokens(source, mode)
    }

    fn collect_semantic_tokens(&mut self, source: &str) -> Result<Vec<SemanticToken>, Self::Error> {
        (**self).collect_semantic_tokens(source)
    }

    fn collect_vscode_tokens(
        &mut self,
        source: &str,
        mode: Mode,
    ) -> Option<Result<TokenStreams, Self::Error>> {
        (**self).collect_vscode_tokens(source, mode)
    }

    fn collect_embedded_tokens<'source>(
        &mut self,
        source: &'source str,
        mode: Mode,
        syntax: SyntaxMode,
    ) -> Option<Result<LanguageOutput<'source>, Self::Error>> {
        (**self).collect_embedded_tokens(source, mode, syntax)
    }
}
