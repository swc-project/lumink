//! Native Rust syntax captures and rust-analyzer semantic tokens.
//!
//! Analysis is confined to the supplied file, using Rust 2024 and `cfg(test)`.
//! No filesystem, sysroot, Cargo workspace, or procedural macro process is used.

use lumink_core::{Language, LanguageMetadata, Mode, SyntaxMode, TokenStreams};

macro_rules! vocabulary {
    (
        $(#[$meta:meta])*
        $kind_visibility:vis $kind:ident, $visibility:vis $names:ident,
        {$($variant:ident => $name:literal),+ $(,)?}
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug)]
        $kind_visibility enum $kind { $($variant),+ }
        $visibility const $names: &[&str] = &[$($name),+];
    };
}

mod collect;
mod defaults;
mod events;
mod literal;
mod semantic;
mod session;
mod syntax;
mod vscode;

pub use session::RustSession;

static METADATA: LanguageMetadata = LanguageMetadata {
    language: "rust",
    capture_names: syntax::CAPTURE_NAMES,
    legend: semantic::LEGEND,
    modes: &[Mode::SyntaxOnly, Mode::Combined, Mode::SemanticOnly],
    semantic_fallbacks: defaults::FALLBACKS,
};

/// Rust 2024 highlighting. Syntax-only requests consume parser events without building a tree.
/// Combined highlighting replays syntax events from the isolated rust-analyzer
/// database's cached parse and overlays its semantic tokens.
/// For repeated edits or a document's Rust code blocks, see [`RustSession`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Rust;

/// A failure to construct or query the native analysis database.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RustError {
    SourceTooLarge,
    Syntax(lumink_core::InvalidOutput),
    AnalysisCancelled,
    InvalidVirtualRoot,
}

impl std::fmt::Display for RustError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Syntax(error) => write!(f, "syntax output: {error}"),
            Self::SourceTooLarge => f.write_str("source exceeds the Rust parser byte range"),
            Self::AnalysisCancelled => f.write_str("Rust analysis was cancelled"),
            Self::InvalidVirtualRoot => {
                f.write_str("cannot construct the virtual Rust source root")
            }
        }
    }
}

impl std::error::Error for RustError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Syntax(error) => Some(error),
            _ => None,
        }
    }
}

impl Language for Rust {
    type Error = RustError;

    fn metadata(&self) -> &'static LanguageMetadata {
        &METADATA
    }

    fn collect_tokens(&mut self, source: &str, mode: Mode) -> Result<TokenStreams, Self::Error> {
        collect::tokens(source, mode, SyntaxMode::Zed, None)
    }

    fn collect_vscode_tokens(
        &mut self,
        source: &str,
        mode: Mode,
    ) -> Option<Result<TokenStreams, Self::Error>> {
        Some(collect::tokens(source, mode, SyntaxMode::Vscode, None))
    }
}
