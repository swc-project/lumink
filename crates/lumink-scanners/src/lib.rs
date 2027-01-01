//! Syntax highlighting for Lumink. Each language is a zero-sized type
//! implementing [`lumink_core::Language`]. Related dialects share scanning
//! code and can be registered independently.
//!
//! Both [`lumink_core::Mode::SyntaxOnly`] and [`lumink_core::Mode::Combined`]
//! produce syntax without semantic tokens. Hosts can delegate complete script
//! elements to languages registered with [`lumink_core::EmbeddedHighlighter`].
//!
//! ```
//! # #[cfg(feature = "config")]
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! use lumink_core::{Mode, SyntaxMode, tokenize_with_syntax};
//! use lumink_scanners::dotenv::Dotenv;
//!
//! let text = r#"HOST="${REGION}.example.org""#;
//! let doc = tokenize_with_syntax(&mut Dotenv, text, Mode::SyntaxOnly, SyntaxMode::Zed)?;
//! let names = doc.metadata().capture_names;
//! let variable = doc.captures().unwrap().iter()
//!     .find(|c| names[c.kind.0 as usize] == "string.escape").unwrap();
//! assert_eq!(variable.range, (6..15).into());
//! # Ok(())
//! # }
//! # #[cfg(not(feature = "config"))]
//! # fn main() {}
//! ```

// Only a subset of the shared helpers and projection operations are used
// in a single-family build. The default build checks them all.
#[cfg_attr(not(feature = "all"), allow(dead_code))]
mod ascii;
#[cfg_attr(not(feature = "all"), allow(dead_code))]
#[cfg(feature = "code")]
mod code;
#[cfg(any(feature = "code", feature = "shell"))]
#[cfg_attr(not(feature = "all"), allow(dead_code))]
mod escape;
#[cfg_attr(not(feature = "all"), allow(dead_code, unused_macros, unused_imports))]
mod language;
#[cfg_attr(not(feature = "all"), allow(dead_code))]
#[cfg_attr(not(feature = "all"), allow(unused_macros, unused_imports))]
mod projection;

#[cfg_attr(not(feature = "all"), allow(unused_imports))]
pub(crate) use {language::languages, projection::captures};

#[cfg(feature = "html")]
#[cfg_attr(not(feature = "all"), allow(dead_code))]
mod markup;
#[cfg(any(feature = "haml", feature = "percent"))]
mod ruby_expr;

#[cfg(feature = "angular-html")]
pub mod angular_html;
#[cfg(feature = "awk")]
pub mod awk;
#[cfg(feature = "bat")]
pub mod bat;
#[cfg(feature = "blade")]
pub mod blade;
#[cfg(feature = "cmake")]
pub mod cmake;
#[cfg(feature = "csharp")]
pub mod csharp;
#[cfg(feature = "cypher")]
pub mod cypher;
#[cfg(feature = "dockerfile")]
pub mod dockerfile;
#[cfg(feature = "fish")]
pub mod fish;
#[cfg(feature = "fsharp")]
pub mod fsharp;
#[cfg(feature = "groovy")]
pub mod groovy;
#[cfg(feature = "html")]
pub mod html;
#[cfg(feature = "just")]
pub mod just;
#[cfg(feature = "kotlin")]
pub mod kotlin;
#[cfg(feature = "kusto")]
pub mod kusto;
#[cfg(feature = "liquid")]
pub mod liquid;
#[cfg(feature = "makefile")]
pub mod makefile;
#[cfg(feature = "nushell")]
pub mod nushell;
#[cfg(feature = "powershell")]
pub mod powershell;
#[cfg(feature = "pug")]
pub mod pug;
#[cfg(feature = "razor")]
pub mod razor;
#[cfg(feature = "scala")]
pub mod scala;
#[cfg(feature = "sed")]
pub mod sed;
#[cfg(feature = "surrealql")]
pub mod surrealql;
#[cfg(feature = "templ")]
pub mod templ;
#[cfg(feature = "vb")]
pub mod vb;

#[cfg(feature = "vue")]
mod binding_templates;
#[cfg(feature = "vue")]
pub use binding_templates::*;
#[cfg(feature = "handlebars")]
mod brace_templates;
#[cfg(feature = "handlebars")]
pub use brace_templates::*;
#[cfg(feature = "cfamily")]
mod c_family;
#[cfg(feature = "cfamily")]
pub use c_family::*;
#[cfg(feature = "components")]
mod components;
#[cfg(feature = "components")]
pub use components::*;
#[cfg(feature = "config")]
mod config;
#[cfg(feature = "config")]
pub use config::*;
#[cfg(feature = "haml")]
mod indented_templates;
#[cfg(feature = "haml")]
pub use indented_templates::*;
#[cfg(feature = "java")]
mod java_family;
#[cfg(feature = "java")]
pub use java_family::*;
#[cfg(feature = "jinja")]
mod jinja_family;
#[cfg(feature = "jinja")]
pub use jinja_family::*;
#[cfg(feature = "percent")]
mod percent_templates;
#[cfg(feature = "percent")]
pub use percent_templates::*;
#[cfg(feature = "sparql")]
mod rdf;
#[cfg(feature = "sparql")]
pub use rdf::*;
#[cfg(feature = "shader")]
mod shader;
#[cfg(feature = "shader")]
pub use shader::*;
#[cfg(feature = "shell")]
mod shell;
#[cfg(feature = "shell")]
pub use shell::*;
#[cfg(feature = "sql")]
mod sql_dialects;
#[cfg(feature = "sql")]
pub use sql_dialects::*;
#[cfg(feature = "stylesheet")]
mod stylesheet;
#[cfg(feature = "stylesheet")]
pub use stylesheet::*;
#[cfg(feature = "xml")]
mod xml_family;
#[cfg(feature = "xml")]
pub use xml_family::*;
