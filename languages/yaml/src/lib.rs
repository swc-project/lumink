//! Native YAML highlighting from a source-backed event stream.
//!
//! [`Yaml`] emits ordered Zed captures or complete VS Code TextMate scope
//! stacks. YAML has no semantic tokens in any mode. Use [`parser`] to
//! consume syntax events independently of highlighting.

use lumink_core::{InvalidOutput, Language, LanguageMetadata, Legend, Mode, TokenStreams};
pub use lumink_yaml_parser as parser;

mod token;
mod vscode;
mod zed;

static METADATA: LanguageMetadata = LanguageMetadata::new(
    "yaml",
    zed::CAPTURE_NAMES,
    Legend {
        token_types: &[],
        token_modifiers: &[],
    },
    &[Mode::SyntaxOnly, Mode::Combined, Mode::SemanticOnly],
);

/// YAML syntax, including incomplete documents.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Yaml;

/// Failure while projecting YAML syntax into Lumink's byte ranges.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum YamlError {
    SourceTooLarge,
    Syntax(InvalidOutput),
}

impl std::fmt::Display for YamlError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SourceTooLarge => {
                formatter.write_str("YAML source exceeds the supported 32-bit byte range")
            }
            Self::Syntax(error) => write!(formatter, "YAML syntax output: {error}"),
        }
    }
}

impl std::error::Error for YamlError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Syntax(error) => Some(error),
            Self::SourceTooLarge => None,
        }
    }
}

impl Language for Yaml {
    type Error = YamlError;

    fn metadata(&self) -> &'static LanguageMetadata {
        &METADATA
    }

    fn collect_tokens(&mut self, source: &str, mode: Mode) -> Result<TokenStreams, YamlError> {
        u32::try_from(source.len()).map_err(|_| YamlError::SourceTooLarge)?;
        let semantic = Vec::new();
        Ok(match mode {
            Mode::SyntaxOnly | Mode::Combined => TokenStreams::Zed {
                captures: zed::project(source),
                semantic,
            },
            Mode::SemanticOnly => TokenStreams::SemanticOnly { semantic },
        })
    }

    fn collect_vscode_tokens(
        &mut self,
        source: &str,
        _mode: Mode,
    ) -> Option<Result<TokenStreams, YamlError>> {
        Some(
            vscode::project(source)
                .map(|syntax| TokenStreams::Vscode {
                    syntax,
                    semantic: Vec::new(),
                })
                .map_err(|err| match err {
                    InvalidOutput::SourceTooLarge => YamlError::SourceTooLarge,
                    _ => YamlError::Syntax(err),
                }),
        )
    }
}
