use lumink_core::{EmbeddedHighlighter, Highlighter, Theme};
use lumink_language_markdown::Markdown;
use lumink_language_rust::Rust;
use lumink_language_toml::Toml;

pub fn markdown() -> EmbeddedHighlighter<'static> {
    let theme = Theme::from_bytes(lumink_themes::github_dark()).unwrap();
    let mut embedded = EmbeddedHighlighter::new(Highlighter::new(Markdown, &theme).unwrap());
    embedded
        .register(Highlighter::new(Toml, &theme).unwrap())
        .unwrap();
    embedded
        .register(Highlighter::new(Rust, &theme).unwrap())
        .unwrap();
    embedded
}
