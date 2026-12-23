use crate::{
    EmbeddedRegion, InvalidOutput, Language, LanguageMetadata, Mode, PreparedTheme, Style,
    StyledDocument, Theme, TokenizeError, TokenizedDocument,
    compose::compose_prepared_over,
    document::Collection,
    render::{HtmlRenderer, ansi_from_tokens},
};

/// A highlighter that reuses one language instance and its prepared theme.
///
/// Construction checks the requested [`Mode`]. Collection reports unsupported
/// syntax vocabularies and language errors through [`TokenizeError`].
pub struct Highlighter<L> {
    language: L,
    collection: Collection,
    theme: PreparedTheme<'static>,
    html: HtmlRenderer,
}

impl<L: Language> Highlighter<L> {
    /// Highlight syntax only. Use [`Self::with_mode`] for semantic coloring.
    pub fn new(language: L, theme: &Theme<'_>) -> Result<Self, InvalidOutput> {
        Self::with_mode(language, theme, Mode::default())
    }

    /// Choose a coloring [`Mode`]. For semantic tokens without a theme,
    /// use [`crate::tokenize_semantic`].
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

    /// Keep both tokens and styled spans from a single analysis. The document
    /// borrows only `source`, so you can reuse the highlighter immediately.
    pub fn highlight_document<'source>(
        &mut self,
        source: &'source str,
    ) -> Result<HighlightedDocument<'source>, TokenizeError<L::Error>> {
        let tokens = self.collection.collect(&mut self.language, source)?;
        Ok(self.compose_document(tokens, self.theme.base_style))
    }

    /// Render an HTML fragment without storing spans. The highlighter reuses
    /// opening tags across documents. See [`crate::render_html`] for the format.
    pub fn highlight_html(&mut self, source: &str) -> Result<String, TokenizeError<L::Error>> {
        let tokens = self.collection.collect(&mut self.language, source)?;
        Ok(self.html.render(&tokens, &self.theme))
    }

    /// Render terminal text without storing spans. See [`crate::render_ansi`]
    /// for color and control character handling.
    pub fn highlight_ansi(&mut self, source: &str) -> Result<String, TokenizeError<L::Error>> {
        let tokens = self.collection.collect(&mut self.language, source)?;
        Ok(ansi_from_tokens(&tokens, &self.theme))
    }

    /// Let the host paint the document background. Spans omit inherited
    /// backgrounds and resets to the document color, but keep explicit token
    /// backgrounds even when the colors match. [`StyledDocument::background`]
    /// still returns the theme's original background.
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

/// Tokens and styled spans over the same source.
#[derive(Debug)]
pub struct HighlightedDocument<'source> {
    tokens: TokenizedDocument<'source>,
    styled: StyledDocument<'source>,
}

impl<'source> HighlightedDocument<'source> {
    pub(crate) fn into_parts(self) -> (TokenizedDocument<'source>, StyledDocument<'source>) {
        (self.tokens, self.styled)
    }

    pub fn tokens(&self) -> &TokenizedDocument<'source> {
        &self.tokens
    }

    pub fn styled(&self) -> &StyledDocument<'source> {
        &self.styled
    }
}
