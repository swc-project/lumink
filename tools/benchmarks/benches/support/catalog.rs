// Gungraun needs static benchmark names, so the semantic profile has
// to be known before the adapter's metadata is available.
macro_rules! catalog {
    ($($module:ident::$ty:ident,)+) => {
        macro_rules! languages {
            ($register:ident) => {
                $register! {
                    #[cfg(feature = "dart")]
                    dart: lumink_language_dart::Dart, semantic;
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
                    #[cfg(feature = "typescript")]
                    typescript: lumink_language_typescript::TypeScript, syntax;
                    #[cfg(feature = "typescript")]
                    tsx: lumink_language_typescript::Tsx, syntax;
                    #[cfg(feature = "typescript")]
                    javascript: lumink_language_typescript::JavaScript, syntax;
                    #[cfg(feature = "typescript")]
                    jsx: lumink_language_typescript::Jsx, syntax;
                    json: lumink_language_json::Json, syntax;
                    jsonc: lumink_language_json::Jsonc, syntax;
                    $(
                        #[cfg(feature = "scanners")]
                        $module: lumink_scanners::$module::$ty, syntax;
                    )+
                }
            };
        }
        pub(crate) use languages;
    };
}
lumink_test_support::scanners!(catalog);
