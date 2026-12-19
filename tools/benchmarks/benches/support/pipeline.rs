//! The measured operations, shared with the CodSpeed benchmarks.

use lumink_core::{
    HighlightedDocument, Highlighter, Language, Mode, PreparedTheme, StyledDocument, SyntaxMode,
    Theme, TokenStreams, TokenizedDocument, render_html, tokenize,
};
use std::{fmt::Debug, hint::black_box};

pub struct Pipeline<'s, L> {
    source: &'s str,
    language: L,
    tokens: TokenizedDocument<'s>,
    theme: PreparedTheme<'static>,
    highlighter: Highlighter<L>,
}

impl<'s, L: Language + Default> Pipeline<'s, L>
where
    L::Error: Debug,
{
    pub fn new(source: &'s str) -> Self {
        let mut language = L::default();
        let theme = Theme::from_bytes(lumink_themes::github_dark()).unwrap();
        assert_eq!(theme.syntax_mode(), SyntaxMode::Zed);
        let tokens = tokenize(&mut language, source, Mode::SyntaxOnly).unwrap();
        let highlighter = Highlighter::new(L::default(), &theme).unwrap();
        Self {
            source,
            theme: theme.prepare(language.metadata()),
            language,
            tokens,
            highlighter,
        }
    }

    // Keep calls behind Gungraun's measurement boundary even under fat LTO.
    #[inline(never)]
    pub fn collect(&mut self, mode: Mode) -> TokenStreams {
        self.language
            .collect_tokens(black_box(self.source), mode)
            .unwrap()
    }

    #[inline(never)]
    pub fn collect_vscode(&mut self) -> TokenStreams {
        self.language
            .collect_vscode_tokens(black_box(self.source), Mode::SyntaxOnly)
            .expect("missing VS Code projection")
            .unwrap()
    }

    #[inline(never)]
    pub fn compose(&self) -> StyledDocument<'s> {
        self.theme
            .compose_document(black_box(&self.tokens))
            .unwrap()
    }

    #[inline(never)]
    pub fn highlight(&mut self) -> HighlightedDocument<'s> {
        self.highlighter
            .highlight_document(black_box(self.source))
            .unwrap()
    }

    #[inline(never)]
    pub fn e2e(&mut self) -> String {
        render_html(self.highlight().styled())
    }

    #[inline(never)]
    pub fn highlight_html(&mut self) -> String {
        self.highlighter
            .highlight_html(black_box(self.source))
            .unwrap()
    }
}
