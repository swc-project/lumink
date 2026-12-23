use crate::{ByteRange, ColorPatch, Mode, SemanticToken, StylePatch, SyntaxMode, TokenStreams};

/// Host tokens and the regions delegated to other languages.
#[derive(Debug)]
pub struct LanguageOutput<'source> {
    pub tokens: TokenStreams,
    pub embedded: Vec<EmbeddedRegion<'source>>,
}

/// A contiguous slice of the host input, excluding delimiters.
///
/// Use the child's [`LanguageMetadata::language`] and offsets relative to
/// the host input. Siblings must be disjoint. Each nonempty body must be
/// smaller than the host input so recursive highlighting terminates.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EmbeddedRegion<'source> {
    pub language_id: &'source str,
    pub range: ByteRange,
}

/// Token type IDs index `token_types`. Each modifier occupies the bit at
/// its index in `token_modifiers` and must fit in the token's `u32` mask.
#[derive(Debug)]
pub struct Legend {
    pub token_types: &'static [&'static str],
    pub token_modifiers: &'static [&'static str],
}

/// A default style for a semantic token type and its modifiers.
#[derive(Clone, Copy, Debug)]
pub struct SemanticFallback {
    pub syntax: SyntaxMode,
    pub kind: Option<&'static str>,
    pub modifiers: &'static [&'static str],
    /// Try these names in order. Apply `style` over the first match, or
    /// on its own if none match.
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

    /// Look up foreground and font styles using TextMate scopes.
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

/// The vocabulary for one language. IDs must stay valid for as long as
/// a highlighter uses this metadata.
#[derive(Debug)]
pub struct LanguageMetadata {
    pub language: &'static str,
    pub capture_names: &'static [&'static str],
    pub legend: Legend,
    /// Supported coloring modes. Independent semantic export can still
    /// work when [`Mode::SemanticOnly`] is absent.
    pub modes: &'static [Mode],
    /// Language defaults take effect before explicit theme rules.
    pub semantic_fallbacks: &'static [SemanticFallback],
}

impl LanguageMetadata {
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

/// Collect tokens from a UTF-8 source whose byte length fits in `u32`.
///
/// Return the requested [`Mode`] and syntax vocabulary. Every token must
/// span a nonempty range on character boundaries within the original
/// input. IDs and modifier bits must agree with [`Self::metadata`].
///
/// With debug assertions enabled, the core reports invalid ranges, IDs,
/// and stream shapes as [`crate::InvalidOutput`]. Other builds trust the
/// adapter, so invalid output can cause a panic or incorrect highlighting.
pub trait Language {
    type Error;

    fn metadata(&self) -> &'static LanguageMetadata;

    /// Collect Zed captures or, in [`Mode::SemanticOnly`], just semantic tokens.
    ///
    /// Emit captures in source order, longest first at a shared start. Captures
    /// may cross. For identical ranges, later captures take precedence.
    /// Semantic tokens may arrive in any order.
    fn collect_tokens(&mut self, source: &str, mode: Mode) -> Result<TokenStreams, Self::Error>;

    /// Export semantic tokens even if the language lacks semantic-only coloring.
    ///
    /// The default uses [`Mode::SemanticOnly`] when supported. Otherwise it
    /// collects [`Mode::Combined`] and discards the syntax stream. Either
    /// path propagates collection errors.
    fn collect_semantic_tokens(&mut self, source: &str) -> Result<Vec<SemanticToken>, Self::Error> {
        let mode = if self.metadata().modes.contains(&Mode::SemanticOnly) {
            Mode::SemanticOnly
        } else {
            Mode::Combined
        };
        self.collect_tokens(source, mode)
            .map(TokenStreams::into_semantic_tokens)
    }

    /// Collect TextMate scope stacks, or return `None` if unsupported.
    /// In [`Mode::Combined`], return the same semantic tokens as
    /// [`Self::collect_tokens`]. Semantic-only requests bypass this method.
    fn collect_vscode_tokens(
        &mut self,
        _source: &str,
        _mode: Mode,
    ) -> Option<Result<TokenStreams, Self::Error>> {
        None
    }

    /// Report direct child regions alongside the usual host tokens, including
    /// tokens that overlap child bodies. Derive both from the same parse and
    /// leave child highlighting to [`crate::EmbeddedHighlighter`].
    ///
    /// For a given source and mode, child IDs and ranges must agree across
    /// syntax vocabularies. Ignore `syntax` in [`Mode::SemanticOnly`].
    /// Return `None` before parsing to fall back to ordinary collection.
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
