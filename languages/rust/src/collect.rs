//! Select native queries, then project their owned results outside the database.

use lumink_core::{Mode, SyntaxMode, TokenStreams};
use ra_ap_ide::HlRange;
use ra_ap_syntax::ast;

use crate::{RustError, RustSession, semantic, session, syntax, vscode};

pub(super) enum Request {
    Semantic,
    Combined(SyntaxMode),
}

impl From<Mode> for Request {
    fn from(mode: Mode) -> Self {
        match mode {
            Mode::Combined => Self::Combined(SyntaxMode::Zed),
            Mode::Standalone => Self::Semantic,
        }
    }
}

enum SyntaxInput {
    None,
    Zed(ast::SourceFile),
    Vscode(ast::SourceFile),
}

struct Native {
    highlights: Vec<HlRange>,
    syntax: SyntaxInput,
}

pub(super) fn tokens(
    source: &str,
    request: Request,
    session: Option<&mut RustSession>,
) -> Result<TokenStreams, RustError> {
    u32::try_from(source.len()).map_err(|_| RustError::SourceTooLarge)?;
    let Native { highlights, syntax } = analyze(source, request, session)?;
    let semantic = semantic::collect(source, highlights);
    Ok(match syntax {
        SyntaxInput::None => TokenStreams::Standalone { semantic },
        SyntaxInput::Zed(parsed) => TokenStreams::Combined {
            captures: syntax::collect(&parsed),
            semantic,
        },
        SyntaxInput::Vscode(parsed) => TokenStreams::Vscode {
            syntax: vscode::collect(source, parsed).map_err(RustError::Syntax)?,
            semantic,
        },
    })
}

fn analyze(
    source: &str,
    request: Request,
    session: Option<&mut RustSession>,
) -> Result<Native, RustError> {
    let (analysis, file) = session::snapshot(source, session)?;
    let highlights = analysis
        .highlight(semantic::highlight_config(), file)
        .map_err(|_| RustError::AnalysisCancelled)?;
    let syntax = match request {
        Request::Semantic => SyntaxInput::None,
        Request::Combined(mode) => {
            // Reuse the cached parse. Only the CST and highlight ranges need
            // to outlive this snapshot for projection.
            let parsed = analysis
                .parse(file)
                .map_err(|_| RustError::AnalysisCancelled)?;
            match mode {
                SyntaxMode::Zed => SyntaxInput::Zed(parsed),
                SyntaxMode::Vscode => SyntaxInput::Vscode(parsed),
            }
        }
    };
    Ok(Native { highlights, syntax })
}
