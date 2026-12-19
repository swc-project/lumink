//! Shared inputs and measured operations for both benchmark runners.

#[path = "../../corpus.rs"]
pub mod corpus;

mod pipeline;

pub use pipeline::Pipeline;

// Gungraun needs static names. The corpus tests check these profiles against
// the coloring modes and semantic legend advertised by each adapter.
macro_rules! languages {
    ($register:ident) => {
        $register! {
            #[cfg(feature = "go")]
            go: lumink_language_go::Go, semantic;
            #[cfg(feature = "graphql")]
            graphql: lumink_language_graphql::Graphql, syntax;
            #[cfg(feature = "lua")]
            lua: lumink_language_lua::Lua, semantic;
            markdown: lumink_language_markdown::Markdown, syntax;
            #[cfg(feature = "php")]
            php: lumink_language_php::Php, syntax;
            #[cfg(feature = "python")]
            python: lumink_language_python::Python, syntax;
            #[cfg(feature = "rust")]
            rust: lumink_language_rust::Rust, semantic;
            #[cfg(feature = "toml")]
            toml: lumink_language_toml::Toml, semantic;
            #[cfg(feature = "yaml")]
            yaml: lumink_language_yaml::Yaml, syntax;
            typescript: lumink_language_typescript::TypeScript, syntax;
            tsx: lumink_language_typescript::Tsx, syntax;
            javascript: lumink_language_typescript::JavaScript, syntax;
            jsx: lumink_language_typescript::Jsx, syntax;
            json: lumink_language_typescript::Json, syntax;
            jsonc: lumink_language_typescript::Jsonc, syntax;
        }
    };
}

pub(crate) use languages;
