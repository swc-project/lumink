//! One recovering parse, followed by only the selected syntax projection.

use crate::{GraphqlError, vscode, zed};
use apollo_parser::{Parser, cst::CstNode};
use lumink_core::{Capture, SyntaxMode, TokenStreams, VscodeSyntaxBuilder};

enum Projection {
    Zed(Vec<Capture>),
    Vscode(VscodeSyntaxBuilder),
}

pub(super) fn collect(source: &str, syntax: SyntaxMode) -> Result<TokenStreams, GraphqlError> {
    u32::try_from(source.len()).map_err(|_| GraphqlError::SourceTooLarge)?;
    let projection = {
        let parsed = Parser::new(source).parse();
        let document = parsed.document();
        match syntax {
            SyntaxMode::Zed => Projection::Zed(zed::collect(document.syntax())),
            SyntaxMode::Vscode => Projection::Vscode(vscode::collect(document.syntax(), source)),
        }
    };
    // Scope assembly retains only source ranges and static names, so the CST
    // and parser allocations can be released before materializing stacks.
    Ok(match projection {
        Projection::Zed(captures) => TokenStreams::Zed {
            captures,
            semantic: Vec::new(),
        },
        Projection::Vscode(plan) => TokenStreams::Vscode {
            syntax: plan.finish(source).map_err(GraphqlError::Syntax)?,
            semantic: Vec::new(),
        },
    })
}
