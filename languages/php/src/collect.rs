//! Parse once and select one syntax projection; keep parser lifetimes local.

use lumink_core::{ByteRange, SyntaxMode, TokenStreams};
use mago_allocator::LocalArena;
use mago_database::file::{File, FileId};
use mago_syntax::{
    cst::YieldFrom,
    lexer::Lexer,
    parser::parse_file_borrowed_with_settings,
    settings::{LexerSettings, ParserSettings},
    token::Token,
};
use mago_syntax_core::input::Input;

use crate::{PhpError, syntax, vscode};

enum Projection<'source> {
    Zed(Vec<lumink_core::Capture>),
    Vscode(vscode::Plan<'source>),
}

pub(super) fn collect(source: &str, syntax: SyntaxMode) -> Result<TokenStreams, PhpError> {
    u32::try_from(source.len()).map_err(|_| PhpError::SourceTooLarge)?;
    let plan = {
        let arena = LocalArena::new();
        let file = File::ephemeral(
            b"input.php".as_slice().into(),
            source.as_bytes().to_vec().into(),
        );
        let settings = ParserSettings {
            recover_incomplete: true,
            elide_detached_whitespace: true,
            ..ParserSettings::default()
        };
        let program = parse_file_borrowed_with_settings(&arena, &file, settings);
        match syntax {
            SyntaxMode::Zed => Projection::Zed(syntax::collect(program, file.id, source)),
            SyntaxMode::Vscode => Projection::Vscode(vscode::collect(program, file.id, source)),
        }
    };
    Ok(match plan {
        Projection::Zed(plan) => TokenStreams::Zed {
            captures: plan,
            semantic: Vec::new(),
        },
        Projection::Vscode(plan) => TokenStreams::Vscode {
            syntax: plan.finish().map_err(PhpError::Syntax)?,
            semantic: Vec::new(),
        },
    })
}

pub(super) fn tokens(file: FileId, source: &str) -> impl Iterator<Item = Token<'_>> {
    let mut lexer = Lexer::new(
        Input::new(file, source.as_bytes()),
        LexerSettings::default(),
    );
    std::iter::from_fn(move || lexer.advance()).filter_map(Result::ok)
}

pub(super) fn yield_from(source: &str, node: &YieldFrom<'_>) -> Option<ByteRange> {
    let start = node.r#yield.span;
    let end = node.from.span;
    // Preserve any comment between the two words as a separate token.
    source
        .get(start.end.offset as usize..end.start.offset as usize)?
        .bytes()
        .all(|b| b.is_ascii_whitespace())
        .then(|| (start.start.offset..end.end.offset).into())
}

pub(super) fn namespace_relative(name: &[u8]) -> bool {
    name.get(..10)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"namespace\\"))
}
