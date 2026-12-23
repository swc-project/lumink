//! Single-file highlighting for Lua and LuaJIT. Use [`lumink_parser_lua`]
//! for syntax events and [`lumink_parser_lua::doc`] for annotation events.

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

/// Semantic coloring follows local bindings, explicit type annotations,
/// and callable members within the file. It does not instantiate generics
/// or select overloads. Use [`Self::new`] to choose a dialect.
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

    /// LuaCATS and EmmyLua annotations are enabled by default. Disable them
    /// to treat annotations as ordinary comments in every mode and exclude
    /// them from name and type resolution.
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
