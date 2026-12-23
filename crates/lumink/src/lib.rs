//! Highlight source code with your choice of language and theme.
//!
//! [`Highlighter::new`] uses syntax alone. Opt into semantic coloring with
//! [`Highlighter::with_mode`] and [`Mode::Combined`]. Each registered embedded
//! language selects its own mode.
//!
//! With the default features, you can render a Go snippet in a terminal:
//!
//! ```
//! # #[cfg(all(feature = "go", feature = "builtin_themes"))]
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! use lumink::{Highlighter, Theme, go::Go, themes};
//!
//! let theme = Theme::from_bytes(themes::github_dark())?;
//! let mut highlighter = Highlighter::new(Go, &theme)?;
//! print!("{}", highlighter.highlight_ansi("package main\n")?);
//! # Ok(())
//! # }
//! # #[cfg(not(all(feature = "go", feature = "builtin_themes")))]
//! # fn main() {}
//! ```
//!
//! To share Rust analysis across fenced blocks, register one session per
//! Markdown document. Each block still replaces the entire virtual file.
//!
//! ```
//! # #[cfg(all(feature = "markdown", feature = "rust", feature = "builtin_themes"))]
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! use lumink::{EmbeddedHighlighter, Highlighter, Mode, Theme, render_html, themes};
//! use lumink::{markdown::Markdown, rust::RustSession};
//!
//! let theme = Theme::from_bytes(themes::github_dark())?;
//! let mut markdown = EmbeddedHighlighter::new(Highlighter::new(Markdown, &theme)?);
//! markdown.register(Highlighter::with_mode(RustSession::default(), &theme, Mode::Combined)?)?;
//! let doc = markdown.highlight_document("~~~rust\nfn one() {}\n~~~\n\n~~~rust\nfn two() {}\n~~~\n")?;
//! let html = render_html(doc.styled());
//! # assert_eq!(doc.layers().len(), 3);
//! # Ok(())
//! # }
//! # #[cfg(not(all(feature = "markdown", feature = "rust", feature = "builtin_themes")))]
//! # fn main() {}
//! ```

pub use lumink_core::*;

#[cfg(feature = "dart")]
pub use lumink_language_dart as dart;
#[cfg(feature = "go")]
pub use lumink_language_go as go;
#[cfg(feature = "graphql")]
pub use lumink_language_graphql as graphql;
#[cfg(feature = "json")]
pub use lumink_language_json as json;
#[cfg(feature = "lua")]
pub use lumink_language_lua as lua;
#[cfg(feature = "markdown")]
pub use lumink_language_markdown as markdown;
#[cfg(feature = "php")]
pub use lumink_language_php as php;
#[cfg(feature = "python")]
pub use lumink_language_python as python;
#[cfg(feature = "rust")]
pub use lumink_language_rust as rust;
#[cfg(feature = "toml")]
pub use lumink_language_toml as toml;
#[cfg(feature = "typescript")]
pub use lumink_language_typescript as typescript;
#[cfg(feature = "yaml")]
pub use lumink_language_yaml as yaml;

#[cfg(feature = "builtin_themes")]
pub use lumink_themes as themes;
