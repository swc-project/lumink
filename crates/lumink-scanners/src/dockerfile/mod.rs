//! Dockerfile instruction boundaries belong to the builder. Only after
//! selecting the command form do we hand a source range to a shell.

mod arguments;
mod heredoc;
mod scan;

use crate::{projection::Scopes, shell};
use scan::scan;

crate::languages! {
    /// Dockerfile and Containerfile instructions, including BuildKit heredocs.
    ///
    /// The initial command language is sh. Literal SHELL arrays can select Bash,
    /// Zsh or KornShell. Other interpreters keep Dockerfile quoting without guessing
    /// shell syntax. The scanner never evaluates expressions or resolves images.
    struct Dockerfile => "dockerfile";
}

shell::captures! {
    None => "none",
}

#[derive(Clone, Copy)]
enum Part {
    Instruction,
    Onbuild,
    CommentIndent,
    Comment,
    CommentMark,
    Separator,
    Punctuation,
    Expansion,
    Constant,
    Quoted(u8),
    Escape,
    Marker,
    Content { quoted: bool, strip: bool },
    Program,
    Script(shell::Fragment),
}

// zed-extensions/dockerfile 0.3.0, languages/dockerfile/highlights.scm
// and injections.scm. The expansion itself masks any surrounding string.
fn zed(_: Dockerfile, part: Part) -> Option<Kind> {
    Some(match part {
        Part::Instruction | Part::Onbuild | Part::Marker => Kind::Keyword,
        Part::Comment => Kind::Comment,
        Part::Separator => Kind::Operator,
        Part::Punctuation => Kind::Special,
        Part::Expansion => Kind::None,
        Part::Constant => Kind::Constant,
        Part::Quoted(_) | Part::Content { .. } => Kind::String,
        Part::Script(fragment) => return fragment.zed().map(Into::into),
        Part::CommentIndent | Part::CommentMark | Part::Escape | Part::Program => return None,
    })
}

fn root(_: Dockerfile) -> Scopes {
    &["source.dockerfile"]
}

// VS Code extensions/docker/syntaxes/docker.tmLanguage.json (moby c2029cb2).
// Reuse the shell grammar's scopes for the embedded program and here-docs.
fn vscode(_: Dockerfile, part: Part) -> Scopes {
    match part {
        Part::Instruction => &["keyword.other.special-method.dockerfile"],
        Part::Onbuild => &["keyword.control.dockerfile"],
        Part::CommentIndent => &["punctuation.whitespace.comment.leading.dockerfile"],
        Part::Comment => &["comment.line.number-sign.dockerfile"],
        Part::CommentMark => &["punctuation.definition.comment.dockerfile"],
        Part::Quoted(b'\'') => &["string.quoted.single.dockerfile"],
        Part::Quoted(_) => &["string.quoted.double.dockerfile"],
        Part::Escape => &["constant.character.escaped.dockerfile"],
        Part::Program => &["source.shell"],
        Part::Script(fragment) => fragment.vscode(),
        Part::Marker => &["punctuation.definition.string.heredoc.delimiter.shell"],
        Part::Content { quoted, strip } => match (quoted, strip) {
            (true, true) => &["string.quoted.heredoc.indent"],
            (true, false) => &["string.quoted.heredoc.no-indent"],
            (false, true) => &["string.unquoted.heredoc.indent"],
            (false, false) => &["string.unquoted.heredoc.no-indent"],
        },
        Part::Expansion | Part::Constant | Part::Punctuation | Part::Separator => &[],
    }
}
