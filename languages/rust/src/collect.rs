//! Parse directly for syntax, or reuse the analysis snapshot for combined output.

use lumink_core::{Mode, SemanticToken, SyntaxMode, TokenStreams};
use ra_ap_ide::Edition;
use ra_ap_syntax::ast;

use crate::{RustError, RustSession, semantic, session, syntax, vscode};

pub(super) fn tokens(
    source: &str,
    mode: Mode,
    syntax: SyntaxMode,
    session: Option<&mut RustSession>,
) -> Result<TokenStreams, RustError> {
    u32::try_from(source.len()).map_err(|_| RustError::SourceTooLarge)?;
    if mode == Mode::SyntaxOnly {
        let parsed = ast::SourceFile::parse(source, Edition::CURRENT).tree();
        return project(source, parsed, Vec::new(), syntax);
    }

    let (highlights, parsed) = {
        let (analysis, file) = session::snapshot(source, session)?;
        let highlights = analysis
            .highlight(semantic::highlight_config(), file)
            .map_err(|_| RustError::AnalysisCancelled)?;
        // Only the syntax tree and highlight ranges outlive the snapshot.
        let parsed = if mode == Mode::Combined {
            Some(
                analysis
                    .parse(file)
                    .map_err(|_| RustError::AnalysisCancelled)?,
            )
        } else {
            None
        };
        (highlights, parsed)
    };
    let semantic = semantic::collect(source, highlights);
    match parsed {
        Some(file) => project(source, file, semantic, syntax),
        None => Ok(TokenStreams::SemanticOnly { semantic }),
    }
}

fn project(
    source: &str,
    file: ast::SourceFile,
    semantic: Vec<SemanticToken>,
    syntax: SyntaxMode,
) -> Result<TokenStreams, RustError> {
    Ok(match syntax {
        SyntaxMode::Zed => TokenStreams::Zed {
            captures: syntax::collect(&file),
            semantic,
        },
        SyntaxMode::Vscode => TokenStreams::Vscode {
            syntax: vscode::collect(source, file).map_err(RustError::Syntax)?,
            semantic,
        },
    })
}
