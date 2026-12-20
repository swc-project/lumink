//! Highlight source code with a language and a theme.
//!
//! [`Highlighter::new`] highlights syntax by default. Use
//! [`Highlighter::with_mode`] with [`Mode::Combined`] to add semantic colors.
//!
//! With `default-features = false`, enable just the languages you need.
//! For example, `features = ["go", "bash", "css"]` provides these three
//! independent types. Each works with the same highlighting and registration API.
//!
//! ```
//! # #[cfg(all(feature = "go", feature = "bash", feature = "css"))]
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! use lumink::{Highlighter, Theme, bash::Bash, css::Css, go::Go};
//!
//! let theme = Theme::default();
//! let mut go = Highlighter::new(Go, &theme)?;
//! let mut bash = Highlighter::new(Bash, &theme)?;
//! let mut css = Highlighter::new(Css, &theme)?;
//! go.highlight_ansi("package main")?;
//! bash.highlight_ansi("echo $HOME")?;
//! css.highlight_ansi("a { color: red; }")?;
//! # Ok(())
//! # }
//! # #[cfg(not(all(feature = "go", feature = "bash", feature = "css")))]
//! # fn main() {}
//! ```
//!
//! Individual language features use their language IDs. Hyphens become
//! underscores in Rust paths, e.g. `angular-html` provides
//! `angular_html::AngularHtml`. The `typescript` feature includes JavaScript,
//! JSX and TSX. Enable `json` for JSON and JSONC. Syntax-only languages
//! support [`Mode::Combined`] with an empty semantic stream.
//!
//! The default features include built-in themes for terminal rendering.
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
//! Each language in an [`EmbeddedHighlighter`] can use its own mode. The
//! Rust fences below share a session, but each fence replaces the virtual
//! file, so declarations stay local to the block.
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
#[doc(inline)]
pub use lumink_language_dart as dart;
#[cfg(feature = "go")]
#[doc(inline)]
pub use lumink_language_go as go;
#[cfg(feature = "graphql")]
#[doc(inline)]
pub use lumink_language_graphql as graphql;
#[cfg(feature = "json")]
#[doc(inline)]
pub use lumink_language_json as json;
#[cfg(feature = "lua")]
#[doc(inline)]
pub use lumink_language_lua as lua;
#[cfg(feature = "markdown")]
#[doc(inline)]
pub use lumink_language_markdown as markdown;
#[cfg(feature = "php")]
#[doc(inline)]
pub use lumink_language_php as php;
#[cfg(feature = "python")]
#[doc(inline)]
pub use lumink_language_python as python;
#[cfg(feature = "rust")]
#[doc(inline)]
pub use lumink_language_rust as rust;
#[cfg(feature = "toml")]
#[doc(inline)]
pub use lumink_language_toml as toml;
#[cfg(feature = "typescript")]
#[doc(inline)]
pub use lumink_language_typescript as typescript;
#[cfg(feature = "yaml")]
#[doc(inline)]
pub use lumink_language_yaml as yaml;

#[cfg(feature = "builtin_themes")]
pub use lumink_themes as themes;

#[cfg(feature = "angular-html")]
pub use lumink_scanners::angular_html;
#[cfg(feature = "apex")]
pub use lumink_scanners::apex;
#[cfg(feature = "astro")]
pub use lumink_scanners::astro;
#[cfg(feature = "awk")]
pub use lumink_scanners::awk;
#[cfg(feature = "bash")]
pub use lumink_scanners::bash;
#[cfg(feature = "bat")]
pub use lumink_scanners::bat;
#[cfg(feature = "bats")]
pub use lumink_scanners::bats;
#[cfg(feature = "bigquery")]
pub use lumink_scanners::bigquery;
#[cfg(feature = "blade")]
pub use lumink_scanners::blade;
#[cfg(feature = "c")]
pub use lumink_scanners::c;
#[cfg(feature = "cmake")]
pub use lumink_scanners::cmake;
#[cfg(feature = "cpp")]
pub use lumink_scanners::cpp;
#[cfg(feature = "cql")]
pub use lumink_scanners::cql;
#[cfg(feature = "csharp")]
pub use lumink_scanners::csharp;
#[cfg(feature = "css")]
pub use lumink_scanners::css;
#[cfg(feature = "cuda")]
pub use lumink_scanners::cuda;
#[cfg(feature = "cypher")]
pub use lumink_scanners::cypher;
#[cfg(feature = "django")]
pub use lumink_scanners::django;
#[cfg(feature = "dockerfile")]
pub use lumink_scanners::dockerfile;
#[cfg(feature = "dotenv")]
pub use lumink_scanners::dotenv;
#[cfg(feature = "duckdb")]
pub use lumink_scanners::duckdb;
#[cfg(feature = "ejs")]
pub use lumink_scanners::ejs;
#[cfg(feature = "erb")]
pub use lumink_scanners::erb;
#[cfg(feature = "fish")]
pub use lumink_scanners::fish;
#[cfg(feature = "fsharp")]
pub use lumink_scanners::fsharp;
#[cfg(feature = "glsl")]
pub use lumink_scanners::glsl;
#[cfg(feature = "groovy")]
pub use lumink_scanners::groovy;
#[cfg(feature = "haml")]
pub use lumink_scanners::haml;
#[cfg(feature = "handlebars")]
pub use lumink_scanners::handlebars;
#[cfg(feature = "hlsl")]
pub use lumink_scanners::hlsl;
#[cfg(feature = "html")]
pub use lumink_scanners::html;
#[cfg(feature = "ini")]
pub use lumink_scanners::ini;
#[cfg(feature = "java")]
pub use lumink_scanners::java;
#[cfg(feature = "jinja")]
pub use lumink_scanners::jinja;
#[cfg(feature = "just")]
pub use lumink_scanners::just;
#[cfg(feature = "kotlin")]
pub use lumink_scanners::kotlin;
#[cfg(feature = "ksh")]
pub use lumink_scanners::ksh;
#[cfg(feature = "kusto")]
pub use lumink_scanners::kusto;
#[cfg(feature = "less")]
pub use lumink_scanners::less;
#[cfg(feature = "liquid")]
pub use lumink_scanners::liquid;
#[cfg(feature = "makefile")]
pub use lumink_scanners::makefile;
#[cfg(feature = "mustache")]
pub use lumink_scanners::mustache;
#[cfg(feature = "mysql")]
pub use lumink_scanners::mysql;
#[cfg(feature = "nunjucks")]
pub use lumink_scanners::nunjucks;
#[cfg(feature = "nushell")]
pub use lumink_scanners::nushell;
#[cfg(feature = "objective-c")]
pub use lumink_scanners::objective_c;
#[cfg(feature = "objective-cpp")]
pub use lumink_scanners::objective_cpp;
#[cfg(feature = "opencl")]
pub use lumink_scanners::opencl;
#[cfg(feature = "plsql")]
pub use lumink_scanners::plsql;
#[cfg(feature = "postgresql")]
pub use lumink_scanners::postgresql;
#[cfg(feature = "powershell")]
pub use lumink_scanners::powershell;
#[cfg(feature = "pug")]
pub use lumink_scanners::pug;
#[cfg(feature = "razor")]
pub use lumink_scanners::razor;
#[cfg(feature = "sass")]
pub use lumink_scanners::sass;
#[cfg(feature = "scala")]
pub use lumink_scanners::scala;
#[cfg(feature = "scss")]
pub use lumink_scanners::scss;
#[cfg(feature = "sed")]
pub use lumink_scanners::sed;
#[cfg(feature = "sh")]
pub use lumink_scanners::sh;
#[cfg(feature = "shellsession")]
pub use lumink_scanners::shellsession;
#[cfg(feature = "slim")]
pub use lumink_scanners::slim;
#[cfg(feature = "snowflake")]
pub use lumink_scanners::snowflake;
#[cfg(feature = "sparql")]
pub use lumink_scanners::sparql;
#[cfg(feature = "sql")]
pub use lumink_scanners::sql;
#[cfg(feature = "sqlite")]
pub use lumink_scanners::sqlite;
#[cfg(feature = "stylus")]
pub use lumink_scanners::stylus;
#[cfg(feature = "surrealql")]
pub use lumink_scanners::surrealql;
#[cfg(feature = "svelte")]
pub use lumink_scanners::svelte;
#[cfg(feature = "svg")]
pub use lumink_scanners::svg;
#[cfg(feature = "templ")]
pub use lumink_scanners::templ;
#[cfg(feature = "tsql")]
pub use lumink_scanners::tsql;
#[cfg(feature = "turtle")]
pub use lumink_scanners::turtle;
#[cfg(feature = "twig")]
pub use lumink_scanners::twig;
#[cfg(feature = "vb")]
pub use lumink_scanners::vb;
#[cfg(feature = "vue")]
pub use lumink_scanners::vue;
#[cfg(feature = "wxml")]
pub use lumink_scanners::wxml;
#[cfg(feature = "xhtml")]
pub use lumink_scanners::xhtml;
#[cfg(feature = "xml")]
pub use lumink_scanners::xml;
#[cfg(feature = "xslt")]
pub use lumink_scanners::xslt;
#[cfg(feature = "zsh")]
pub use lumink_scanners::zsh;
