//! Native Markdown highlighting over the SWC Markdown parser.
//!
//! VS Code scope stacks are projected from parser events. Zed uses the syntax tree.
//! Markdown supplies no semantic tokens. Opt-in collection reports borrowed
//! fence bodies. The high-level dispatcher chooses and invokes child languages.

use lumink_core::{
    Language, LanguageMetadata, LanguageOutput, Legend, Mode, SyntaxMode, TokenStreams,
};

use embedded::Input;
use swc_next_markdown_parser as parser;

mod embedded;
mod vscode;
mod zed;

static METADATA: LanguageMetadata = LanguageMetadata::new(
    "markdown",
    zed::CAPTURE_NAMES,
    Legend {
        token_types: &[],
        token_modifiers: &[],
    },
    &[Mode::SyntaxOnly, Mode::Combined, Mode::SemanticOnly],
);

/// Source-backed Markdown syntax with Zed and native VS Code vocabularies.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Markdown;

impl Markdown {
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

/// A source-size or syntax-output failure at the Lumink adapter boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MarkdownError {
    SourceTooLarge,
    Syntax(lumink_core::InvalidOutput),
}

impl std::fmt::Display for MarkdownError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SourceTooLarge => {
                formatter.write_str("Markdown source exceeds the supported 32-bit byte range")
            }
            Self::Syntax(error) => write!(formatter, "Markdown syntax output: {error}"),
        }
    }
}

impl std::error::Error for MarkdownError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Syntax(error) => Some(error),
            _ => None,
        }
    }
}

fn collect(
    source: &str,
    mode: Mode,
    syntax: SyntaxMode,
    include_fences: bool,
) -> Result<LanguageOutput<'_>, MarkdownError> {
    u32::try_from(source.len()).map_err(|_| MarkdownError::SourceTooLarge)?;
    let mut embedded = Vec::new();
    let input = Input {
        source,
        regions: include_fences.then_some(&mut embedded),
    };
    let tokens = match (mode, syntax) {
        (Mode::SemanticOnly, _) => {
            input.collect_fences();
            TokenStreams::SemanticOnly {
                semantic: Vec::new(),
            }
        }
        (_, SyntaxMode::Zed) => {
            let options = markdown_tree::ParseOptions {
                dialect: markdown_tree::Dialect::Extended,
                ..Default::default()
            };
            let document = markdown_tree::parse_with_options(source, options);
            if let Some(regions) = input.regions {
                embedded::collect(source, &document.blocks, regions);
            }
            TokenStreams::Zed {
                captures: zed::project(source, &document.syntax()),
                semantic: Vec::new(),
            }
        }
        (_, SyntaxMode::Vscode) => TokenStreams::Vscode {
            syntax: vscode::project(input).map_err(MarkdownError::Syntax)?,
            semantic: Vec::new(),
        },
    };
    Ok(LanguageOutput { tokens, embedded })
}

impl Language for Markdown {
    type Error = MarkdownError;

    fn metadata(&self) -> &'static LanguageMetadata {
        &METADATA
    }

    fn collect_tokens(&mut self, source: &str, mode: Mode) -> Result<TokenStreams, Self::Error> {
        collect(source, mode, SyntaxMode::Zed, false).map(|output| output.tokens)
    }

    fn collect_vscode_tokens(
        &mut self,
        source: &str,
        mode: Mode,
    ) -> Option<Result<TokenStreams, Self::Error>> {
        Some(collect(source, mode, SyntaxMode::Vscode, false).map(|output| output.tokens))
    }

    fn collect_embedded_tokens<'source>(
        &mut self,
        source: &'source str,
        mode: Mode,
        syntax: SyntaxMode,
    ) -> Option<Result<LanguageOutput<'source>, Self::Error>> {
        Some(collect(source, mode, syntax, true))
    }
}
