//! Keep language, collection settings, and theme binding together.

use crate::{
    EmbeddedRegion, InvalidOutput, Language, LanguageMetadata, Mode, PreparedTheme, Style,
    StyledDocument, Theme, TokenizeError, TokenizedDocument,
    compose::compose_prepared_over,
    document::Collection,
    render::{HtmlRenderer, ansi_from_tokens},
};

/// A reusable highlighter bound to one language instance and theme.
///
/// Construction freezes the language vocabulary and binds the theme once.
/// The language must continue to emit token IDs from that vocabulary. Each call
/// composes the new output using the same binding, without exposing
/// an independently pairable theme and document.
pub struct Highlighter<L> {
    language: L,
    collection: Collection,
    theme: PreparedTheme<'static>,
    html: HtmlRenderer,
}

impl<L: Language> Highlighter<L> {
    /// Bind a theme and highlight syntax without running semantic analysis.
    /// Use [`Self::with_mode`] to opt into semantic coloring.
    ///
    /// # Errors
    ///
    /// Returns an error for a language without syntax-only support. Debug builds
    /// also check the language metadata.
    pub fn new(language: L, theme: &Theme<'_>) -> Result<Self, InvalidOutput> {
        Self::with_mode(language, theme, Mode::default())
    }

    /// Bind a theme with an explicit coloring mode. [`Mode::Combined`] overlays
    /// semantics on syntax. [`Mode::SemanticOnly`] skips the syntax projection.
    /// For independent semantic export, use [`crate::tokenize_semantic`].
    ///
    /// # Errors
    ///
    /// Returns an error for an unsupported coloring mode. Debug builds also
    /// check the language metadata.
    /// A missing syntax implementation is reported when collecting a document.
    pub fn with_mode(language: L, theme: &Theme<'_>, mode: Mode) -> Result<Self, InvalidOutput> {
        let collection = Collection::highlighting(language.metadata(), mode, theme.syntax_mode())?;
        let theme = theme.prepare(collection.metadata());
        Ok(Self {
            language,
            collection,
            theme,
            html: HtmlRenderer::default(),
        })
    }

    /// The vocabulary captured at construction, including the LSP legend.
    pub fn metadata(&self) -> &'static LanguageMetadata {
        self.collection.metadata()
    }

    /// Analyze once and retain both tokens and the composition for reuse.
    ///
    /// The result borrows only `source`, so it can outlive this highlighter or
    /// remain in use while the next document is collected.
    ///
    /// # Errors
    ///
    /// Returns the language's collection error or an invalid-output error.
    pub fn highlight_document<'source>(
        &mut self,
        source: &'source str,
    ) -> Result<HighlightedDocument<'source>, TokenizeError<L::Error>> {
        let tokens = self.collection.collect(&mut self.language, source)?;
        Ok(self.compose_document(tokens, self.theme.base_style))
    }

    /// Highlight directly into an embeddable HTML fragment.
    ///
    /// Reuses opening tags across inputs. All modes stream the composition
    /// to the renderer without collecting a styled document.
    ///
    /// # Errors
    ///
    /// Returns the same tokenization errors as [`Self::highlight_document`].
    pub fn highlight_html(&mut self, source: &str) -> Result<String, TokenizeError<L::Error>> {
        let tokens = self.collection.collect(&mut self.language, source)?;
        Ok(self.html.render(&tokens, &self.theme))
    }

    /// Highlight directly into terminal text without storing styled spans.
    ///
    /// # Errors
    ///
    /// Returns the same tokenization errors as [`Self::highlight_document`].
    pub fn highlight_ansi(&mut self, source: &str) -> Result<String, TokenizeError<L::Error>> {
        let tokens = self.collection.collect(&mut self.language, source)?;
        Ok(ansi_from_tokens(&tokens, &self.theme))
    }

    /// Highlight over a background painted by the host.
    ///
    /// Spans omit the inherited document background, including explicit resets
    /// to it. Token-specific backgrounds are retained even if their color
    /// equals the document background. Other style fields are unchanged.
    /// The styled document still exposes the theme's original foreground and
    /// background for hosts that want to use them.
    ///
    /// # Errors
    /// Returns the same tokenization errors as [`Self::highlight_document`].
    pub fn highlight_overlay<'source>(
        &mut self,
        source: &'source str,
    ) -> Result<HighlightedDocument<'source>, TokenizeError<L::Error>> {
        let tokens = self.collection.collect(&mut self.language, source)?;
        let mut base = self.theme.base_style;
        base.background = None;
        Ok(self.compose_document(tokens, base))
    }

    pub(crate) fn highlight_with_regions<'source>(
        &mut self,
        source: &'source str,
    ) -> Result<(HighlightedDocument<'source>, Vec<EmbeddedRegion<'source>>), TokenizeError<L::Error>>
    {
        let (tokens, embedded) = self
            .collection
            .collect_with_regions(&mut self.language, source)?;
        Ok((
            self.compose_document(tokens, self.theme.base_style),
            embedded,
        ))
    }

    fn compose_document<'source>(
        &self,
        tokens: TokenizedDocument<'source>,
        span_base: Style,
    ) -> HighlightedDocument<'source> {
        let styled = StyledDocument {
            source: tokens.source(),
            base: self.theme.base_style,
            spans: compose_prepared_over(&tokens, &self.theme, span_base),
        };
        HighlightedDocument { tokens, styled }
    }
}

/// One analysis and its composition over the same borrowed source.
#[derive(Debug)]
pub struct HighlightedDocument<'source> {
    tokens: TokenizedDocument<'source>,
    styled: StyledDocument<'source>,
}

impl<'source> HighlightedDocument<'source> {
    pub(crate) fn into_parts(self) -> (TokenizedDocument<'source>, StyledDocument<'source>) {
        (self.tokens, self.styled)
    }

    /// Absolute token streams for inspection and LSP encoding.
    pub fn tokens(&self) -> &TokenizedDocument<'source> {
        &self.tokens
    }

    /// Reuse this composition with the HTML and ANSI renderers.
    pub fn styled(&self) -> &StyledDocument<'source> {
        &self.styled
    }
}
