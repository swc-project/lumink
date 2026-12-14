//! Lua syntax and semantic highlighting from a native, recovering parser.

use emmylua_parser::{LuaLanguageLevel, LuaParser, LuaSyntaxTree, ParserConfig};
use lumink_core::{Language, LanguageMetadata, Mode, SyntaxMode, TokenStreams};

mod collect;
mod semantic;
mod syntax;
mod vscode;
mod walk;

static METADATA: LanguageMetadata = LanguageMetadata {
    language: "lua",
    capture_names: syntax::CAPTURE_NAMES,
    legend: semantic::LEGEND,
    semantic_fallbacks: &[],
    modes: &[Mode::SyntaxOnly, Mode::Combined, Mode::SemanticOnly],
};

/// The standard Lua runtime whose syntax and builtin declarations are available.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum LuaVersion {
    Lua51,
    Lua52,
    Lua53,
    #[default]
    Lua54,
    LuaJit,
}

impl LuaVersion {
    fn level(self) -> LuaLanguageLevel {
        match self {
            Self::Lua51 => LuaLanguageLevel::Lua51,
            Self::Lua52 => LuaLanguageLevel::Lua52,
            Self::Lua53 => LuaLanguageLevel::Lua53,
            Self::Lua54 => LuaLanguageLevel::Lua54,
            Self::LuaJit => LuaLanguageLevel::LuaJIT,
        }
    }
}

/// Single-file Lua highlighting with selected standard-library declaration facts.
///
/// Semantic tokens follow LuaLS's default settings: variables and annotations
/// are enabled, while lexical keywords and literals remain syntax captures.
#[derive(Clone, Copy, Debug, Default)]
pub struct Lua {
    version: LuaVersion,
}

impl Lua {
    #[must_use]
    pub const fn new(version: LuaVersion) -> Self {
        Self { version }
    }

    fn parse(&self, source: &str) -> Result<LuaSyntaxTree, LuaError> {
        u32::try_from(source.len()).map_err(|_| LuaError::SourceTooLarge)?;
        Ok(LuaParser::parse(
            source,
            ParserConfig::with_level(self.version.level()),
        ))
    }

    fn collect(
        &self,
        source: &str,
        mode: Mode,
        syntax: SyntaxMode,
    ) -> Result<TokenStreams, LuaError> {
        let tree = self.parse(source)?;
        let root = tree.get_red_root();
        collect::collect(&root, source, self.version, mode, syntax)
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
        self.collect(source, mode, SyntaxMode::Zed)
    }

    fn collect_vscode_tokens(
        &mut self,
        source: &str,
        mode: Mode,
    ) -> Option<Result<TokenStreams, Self::Error>> {
        Some(self.collect(source, mode, SyntaxMode::Vscode))
    }
}
