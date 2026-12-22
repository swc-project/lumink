//! Single-file Lua highlighting.
//!
//! [Lua] projects syntax into the selected editor vocabulary and resolves
//! names only when requested. Annotations are enabled by default.
//! Use [lumink_parser_lua] directly for Lua and LuaJIT syntax events, and
//! [lumink_parser_lua::doc] for annotation syntax.

use lumink_core::{Language, LanguageMetadata, Mode, SyntaxMode, TokenStreams};

mod collect;
mod semantic;
mod syntax;
mod vscode;

static METADATA: LanguageMetadata = LanguageMetadata {
    language: "lua",
    capture_names: syntax::CAPTURE_NAMES,
    legend: semantic::LEGEND,
    semantic_fallbacks: &[],
    modes: &[Mode::SyntaxOnly, Mode::Combined, Mode::SemanticOnly],
};

pub use lumink_parser_lua::LuaVersion;

/// Single-file Lua highlighting with selected standard-library declaration facts.
///
/// Defaults to Lua 5.5. Use [Lua::new] to select a different [LuaVersion].
/// LuaCATS and EmmyLua annotations are enabled by default. Syntax uses only
/// the written roles. Semantic modes also follow local bindings, explicit
/// parameter and result types, and callable members within this file.
/// Generic instantiation and overload selection are outside this analysis.
#[derive(Clone, Copy, Debug)]
pub struct Lua {
    version: LuaVersion,
    annotations: bool,
}

impl Default for Lua {
    fn default() -> Self {
        Self::new(LuaVersion::default())
    }
}

impl Lua {
    #[must_use]
    pub const fn new(version: LuaVersion) -> Self {
        Self {
            version,
            annotations: true,
        }
    }

    /// Enable or disable parsing of LuaCATS and EmmyLua annotations in all modes.
    ///
    /// With annotations disabled, short and long comments keep ordinary Lua
    /// comment scopes. Tags and types produce no extra syntax or semantic
    /// tokens and cannot influence the types of Lua bindings.
    ///
    /// ```
    /// use lumink_language_lua::{Lua, LuaVersion};
    /// let lua = Lua::new(LuaVersion::LuaJit).with_annotations(false);
    /// ```
    #[must_use]
    pub const fn with_annotations(mut self, enabled: bool) -> Self {
        self.annotations = enabled;
        self
    }
}

#[derive(Debug)]
pub enum LuaError {
    SourceTooLarge,
    Syntax(lumink_core::InvalidOutput),
}

impl std::fmt::Display for LuaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SourceTooLarge => f.write_str("source exceeds the Lua parser's byte range"),
            Self::Syntax(error) => write!(f, "Lua syntax output: {error}"),
        }
    }
}

impl std::error::Error for LuaError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Syntax(error) => Some(error),
            _ => None,
        }
    }
}

impl Language for Lua {
    type Error = LuaError;

    fn metadata(&self) -> &'static LanguageMetadata {
        &METADATA
    }

    fn collect_tokens(&mut self, source: &str, mode: Mode) -> Result<TokenStreams, Self::Error> {
        collect::collect(source, *self, mode, SyntaxMode::Zed)
    }

    fn collect_vscode_tokens(
        &mut self,
        source: &str,
        mode: Mode,
    ) -> Option<Result<TokenStreams, Self::Error>> {
        Some(collect::collect(source, *self, mode, SyntaxMode::Vscode))
    }
}
