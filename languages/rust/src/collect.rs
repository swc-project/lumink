//! Parse directly for syntax, or reuse the analysis snapshot for combined output.

use lumink_core::{ByteRange, Mode, SemanticToken, SyntaxMode, TokenStreams};
use ra_ap_parser::{Edition, LexedStr, StrStep, SyntaxKind, TopEntryPoint};
use ra_ap_syntax::{AstNode, NodeOrToken, ast};

use crate::{RustError, RustSession, events, semantic, session, syntax, vscode};

pub(super) fn tokens(
    source: &str,
    mode: Mode,
    syntax: SyntaxMode,
    session: Option<&mut RustSession>,
) -> Result<TokenStreams, RustError> {
    u32::try_from(source.len()).map_err(|_| RustError::SourceTooLarge)?;
    if mode == Mode::SyntaxOnly {
        return project(Input { source, tree: None }, Vec::new(), syntax);
    }

    let (highlights, parsed) = {
        let (analysis, file) = session::snapshot(source, session)?;
        let highlights = analysis
            .highlight(semantic::highlight_config(), file)
            .map_err(|_| RustError::AnalysisCancelled)?;
        // highlight and parse share the snapshot's tracked EditionedFileId::parse
        // query. Replay its result for Combined without parsing the text again.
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
    let Some(parsed) = parsed else {
        return Ok(TokenStreams::SemanticOnly { semantic });
    };
    project(
        Input {
            source,
            tree: Some(parsed),
        },
        semantic,
        syntax,
    )
}

fn project(
    input: Input<'_>,
    semantic: Vec<SemanticToken>,
    syntax: SyntaxMode,
) -> Result<TokenStreams, RustError> {
    Ok(match syntax {
        SyntaxMode::Zed => TokenStreams::Zed {
            captures: syntax::collect(input),
            semantic,
        },
        SyntaxMode::Vscode => TokenStreams::Vscode {
            syntax: vscode::collect(input).map_err(RustError::Syntax)?,
            semantic,
        },
    })
}

pub(super) struct Input<'a> {
    pub source: &'a str,
    tree: Option<ast::SourceFile>,
}

pub(super) trait Sink {
    fn reserve(&mut self, tokens: usize);
    fn enter(&mut self, kind: SyntaxKind);
    fn exit(&mut self);
    fn token(&mut self, kind: SyntaxKind, range: ByteRange);
}

impl Input<'_> {
    pub fn walk(self, sink: &mut impl Sink) {
        if self.tree.is_none() && !events::script(self.source) {
            events::walk(self.source, sink);
            return;
        }
        // Count bytes from the lossless stream. Joint punctuation and tuple
        // fields like x.0.1 can consume more or fewer lexer tokens than they emit.
        let mut start = 0;
        let mut step = |step: StrStep<'_>| match step {
            StrStep::Enter { kind } => sink.enter(kind),
            StrStep::Exit => sink.exit(),
            StrStep::Token { kind, text } => {
                let end = start + text.len() as u32;
                sink.token(kind, (start..end).into());
                start = end;
            }
            // Diagnostics consume no bytes. Recovery nodes and tokens still flow through.
            StrStep::Error { .. } => {}
        };
        if let Some(file) = self.tree {
            replay(&file, step);
        } else {
            let lexed = LexedStr::new(Edition::CURRENT, self.source);
            let output = TopEntryPoint::SourceFile.parse(&lexed.to_input(Edition::CURRENT));
            let eof = lexed.intersperse_trivia(&output, &mut step);
            debug_assert!(eof);
        }
        debug_assert_eq!(start as usize, self.source.len());
    }
}

// Analysis exposes its lossless green tree, but doesn't retain parser Output.
// Read its children by reference without materializing syntax nodes or tokens.
// RustLanguage stores SyntaxKind as the raw u16 on each green element.
fn replay(file: &ast::SourceFile, mut step: impl FnMut(StrStep<'_>)) {
    let root = file.syntax();
    step(StrStep::Enter { kind: root.kind() });
    let mut stack = vec![root.green().children()];
    while let Some(children) = stack.last_mut() {
        match children.next() {
            Some(NodeOrToken::Node(node)) => {
                step(StrStep::Enter {
                    kind: node.kind().0.into(),
                });
                stack.push(node.children());
            }
            Some(NodeOrToken::Token(token)) => step(StrStep::Token {
                kind: token.kind().0.into(),
                text: token.text(),
            }),
            None => {
                stack.pop();
                step(StrStep::Exit);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rust;
    use lumink_core::{tokenize, tokenize_with_syntax};

    #[test]
    fn event_spans_match_the_tree_at_each_edit_boundary() {
        let cases = [
            "\r\n---cargo\n[dependencies]\n---\nfn after() {}\n// trailing",
            "#! [no_std]\nfn a() {} /* gap */ fn b() { let _ = a /* */ ::<T> (1); }",
            "#![allow(unused)]\nfn f<'r#gen>(x: &'r#gen str) { g!(a::<B<C>>(x)); }",
            "fn f() { a. /* gap */ 0.1; x += a.0. /* comment */ await; } // é",
            "k#fn f(r#type: u32) { let _ = r#type; }\nfn after() {}",
            "#!/usr/bin/env rust-script\r\n//! 🦀\r\n#[a::b(nested(名, r#gen))]\nfn f() {}",
            "fn f(S { ref x, y: z }: S) { let _ = S { x, y: a::b::<Vec<Vec<u8>>>(z) }; }",
            "fn f() { a.0.1.2 += b.0.await; n >>= 1; x..=y; t.1e0; /* a /* b */ c */ }",
            "macro_rules! m { ($x /* gap */ :expr) => { m!(a::b : : c, $x) } }",
            r##"fn 名() { let _ = ("é\n", b"\xF0", c"\q", cr#"\n"#, b'\t', '\u{1F980}'); }"##,
        ];
        for case in cases {
            for end in case.char_indices().map(|(i, _)| i).chain([case.len()]) {
                let source = &case[..end];
                let file = ast::SourceFile::parse(source, Edition::CURRENT).tree();
                let tree = || Input {
                    source,
                    tree: Some(file.clone()),
                };
                let zed = tokenize(&mut Rust, source, Mode::SyntaxOnly).unwrap();
                assert_eq!(
                    zed.captures().unwrap(),
                    syntax::collect(tree()),
                    "{source:?}"
                );
                let vscode =
                    tokenize_with_syntax(&mut Rust, source, Mode::SyntaxOnly, SyntaxMode::Vscode)
                        .unwrap();
                let expected = vscode::collect(tree()).unwrap();
                assert!(
                    vscode.vscode_syntax().unwrap().runs().eq(expected.runs()),
                    "{source:?}"
                );
            }
        }
    }
}
