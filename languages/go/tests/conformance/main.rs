const PARSER_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../parsers/go");

mod bindings;
mod fixtures;
mod gopls_conformance;
mod members;
mod recovery;
mod semantic_styles;
mod vscode_syntax;
mod zed_conformance;
