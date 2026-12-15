//! Project each source token into the selected streams using shared declaration facts.

use std::borrow::Borrow;

use gosyn::ast::File;
use gosyn::{LexicalToken, TokenSpan};
use lumink_core::{Mode, SemanticToken, SyntaxMode, TokenStreams};

use crate::semantic::{self, TokenFacts};
use crate::{GoError, context::TypeContext, syntax, vscode};

pub(super) fn collect(
    source: &str,
    mode: Mode,
    syntax: SyntaxMode,
) -> Result<TokenStreams, GoError> {
    u32::try_from(source.len()).map_err(|_| GoError::SourceTooLarge)?;
    match (mode, syntax) {
        (Mode::SemanticOnly, _) => collect_selected::<(), true>(source),
        (Mode::SyntaxOnly, SyntaxMode::Zed) => {
            collect_selected::<syntax::Projection, false>(source)
        }
        (Mode::SyntaxOnly, SyntaxMode::Vscode) => {
            collect_selected::<vscode::Projection, false>(source)
        }
        (Mode::Combined, SyntaxMode::Zed) => collect_selected::<syntax::Projection, true>(source),
        (Mode::Combined, SyntaxMode::Vscode) => {
            collect_selected::<vscode::Projection, true>(source)
        }
    }
}

fn collect_selected<S: SyntaxProjection, const SEMANTIC: bool>(
    source: &str,
) -> Result<TokenStreams, GoError> {
    let (syntax, semantic) = match gosyn::parse_source_with_tokens(source) {
        Ok((file, tokens)) => {
            // Syntax can use structural roles without resolving declarations.
            let (facts, context) = if SEMANTIC {
                semantic::analyze(&file, source, &tokens)
            } else {
                Default::default()
            };
            let syntax = S::collect(&file, &facts, context);
            drop(file);
            project::<S, SEMANTIC>(source, tokens.iter(), Some(&facts), syntax)
        }
        Err(_) => {
            // A failed parse returns no spans. Scan the whole file so tokens after
            // the syntax error are included and later lexical errors still surface.
            let tokens = gosyn::tokenize_source(source)
                .map_err(|error| GoError::Lexical(error.to_string()))?;
            project::<S, SEMANTIC>(source, lexical_spans(source, tokens), None, S::default())
        }
    };
    // Release the tokens and binding tables before normalizing TextMate scopes.
    syntax.finish(source, semantic)
}

// The standalone lexer only reports scalar positions. Its non-overlapping
// tokens let us advance one UTF-8 cursor without building an offset table.
fn lexical_spans(
    source: &str,
    tokens: Vec<LexicalToken>,
) -> impl ExactSizeIterator<Item = TokenSpan> + '_ {
    let mut chars = source.char_indices();
    let mut scalar = 0;
    let mut byte_offset = move |position| {
        if position > scalar {
            chars.nth(position - scalar - 1);
            scalar = position;
        }
        chars.offset()
    };
    tokens.into_iter().map(move |token| TokenSpan {
        start: token.start,
        end: token.end,
        byte_start: byte_offset(token.start),
        byte_end: byte_offset(token.end),
        kind: token.token.kind(),
    })
}

fn project<S: SyntaxProjection, const SEMANTIC: bool>(
    source: &str,
    tokens: impl ExactSizeIterator<Item = impl Borrow<TokenSpan>>,
    facts: Option<&semantic::Facts>,
    mut syntax: S,
) -> (S, Vec<SemanticToken>) {
    syntax.begin_tokens(source, tokens.len());
    if !SEMANTIC {
        for token in tokens {
            syntax.token(source, token.borrow(), TokenFacts::default());
        }
        return (syntax, Vec::new());
    }
    let mut semantic = semantic::Projection::new(source, facts);
    for token in tokens {
        let token = token.borrow();
        let token_facts = facts
            .map(|facts| facts.for_token(token))
            .unwrap_or_default();
        semantic.token(token, token_facts);
        syntax.token(source, token, token_facts);
    }
    (syntax, semantic.finish())
}

/// Only the chosen syntax vocabulary builds roles or materializes output.
trait SyntaxProjection: Default {
    fn collect(file: &File, facts: &semantic::Facts, context: TypeContext) -> Self;
    fn begin_tokens(&mut self, _source: &str, _token_count: usize) {}
    fn token(&mut self, source: &str, token: &TokenSpan, facts: TokenFacts<'_>);
    fn finish(self, source: &str, semantic: Vec<SemanticToken>) -> Result<TokenStreams, GoError>;
}

impl SyntaxProjection for () {
    fn collect(_: &File, _: &semantic::Facts, _: TypeContext) {}

    fn token(&mut self, _: &str, _: &TokenSpan, _: TokenFacts<'_>) {}

    fn finish(self, _: &str, semantic: Vec<SemanticToken>) -> Result<TokenStreams, GoError> {
        Ok(TokenStreams::SemanticOnly { semantic })
    }
}

impl SyntaxProjection for syntax::Projection {
    fn collect(file: &File, facts: &semantic::Facts, context: TypeContext) -> Self {
        Self::collect(file, facts, context)
    }

    fn begin_tokens(&mut self, _: &str, token_count: usize) {
        self.begin_tokens(token_count);
    }

    fn token(&mut self, source: &str, token: &TokenSpan, facts: TokenFacts<'_>) {
        self.token(source, token, facts.builtin());
    }

    fn finish(self, _: &str, semantic: Vec<SemanticToken>) -> Result<TokenStreams, GoError> {
        Ok(TokenStreams::Zed {
            captures: self.finish(),
            semantic,
        })
    }
}

impl SyntaxProjection for vscode::Projection {
    fn collect(file: &File, _: &semantic::Facts, context: TypeContext) -> Self {
        drop(context);
        Self::collect(file)
    }

    fn begin_tokens(&mut self, source: &str, _: usize) {
        self.begin_tokens(source);
    }

    fn token(&mut self, source: &str, token: &TokenSpan, _: TokenFacts<'_>) {
        self.token(source, token);
    }

    fn finish(self, source: &str, semantic: Vec<SemanticToken>) -> Result<TokenStreams, GoError> {
        Ok(TokenStreams::Vscode {
            syntax: self.finish(source).map_err(GoError::Syntax)?,
            semantic,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumink_core::ByteRange;

    #[test]
    fn import_names_and_format_verbs_use_utf8_ranges_after_unicode() {
        let source =
            "package 示例\r\nimport \"fmt\"\r\nvar 消息 = fmt.Sprintf(\"你好%s\", \"世界\")";
        let tokens = collect(source, Mode::SemanticOnly, SyntaxMode::Zed)
            .unwrap()
            .into_semantic_tokens();
        let classification = |text: &str| {
            let start = source.find(text).unwrap() as u32;
            let range = ByteRange {
                start,
                end: start + text.len() as u32,
            };
            let token = tokens.iter().find(|token| token.range == range).unwrap();
            (
                semantic::LEGEND.token_types[token.kind.0 as usize],
                token.modifiers,
            )
        };
        assert_eq!(classification("fmt"), ("namespace", 0));
        assert_eq!(classification("%s"), ("string", 1 << 7));
    }

    #[test]
    fn syntax_projects_binding_facts_without_emitting_semantic_tokens() {
        let source = r#"package p
import _ "fmt"
func size(s string) int { return len(s) }
func shadow(len func(string) int) int { return len("fmt") }
"#;
        let (file, tokens) = gosyn::parse_source_with_tokens(source).unwrap();
        let (facts, context) = semantic::analyze(&file, source, &tokens);
        let mut zed = syntax::Projection::collect(&file, &facts, context);
        let mut textmate = vscode::Projection::collect(&file);
        zed.begin_tokens(tokens.len());
        textmate.begin_tokens(source);
        for token in &tokens {
            let token_facts = facts.for_token(token);
            SyntaxProjection::token(&mut zed, source, token, token_facts);
            SyntaxProjection::token(&mut textmate, source, token, token_facts);
        }

        let first_range = |name: &str| {
            let start = source.find(name).unwrap() as u32;
            ByteRange {
                start,
                end: start + name.len() as u32,
            }
        };
        let builtins: Vec<_> = zed
            .finish()
            .into_iter()
            .filter(|capture| syntax::CAPTURE_NAMES[capture.kind.0 as usize] == "function.builtin")
            .map(|capture| capture.range)
            .collect();
        assert_eq!(builtins, [first_range("len")]);

        let imports: Vec<_> = textmate
            .finish(source)
            .unwrap()
            .runs()
            .filter(|(_, scopes)| scopes.contains("entity.name.import.go"))
            .map(|(range, _)| range)
            .collect();
        assert_eq!(imports, [first_range("fmt")]);
    }

    #[test]
    fn syntax_only_distinguishes_import_paths_from_ordinary_strings() {
        let source = "package 示例\nimport (\n _ \"fmt\"\n)\nvar s = \"fmt\"";
        let TokenStreams::Vscode { syntax, semantic } =
            collect(source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap()
        else {
            panic!("expected native scopes")
        };
        assert!(semantic.is_empty());
        let ranges: Vec<_> = syntax
            .runs()
            .filter(|(_, s)| s.contains("entity.name.import.go"))
            .map(|(r, _)| r)
            .collect();
        let start = source.find("fmt").unwrap() as u32;
        assert_eq!(
            ranges,
            [ByteRange {
                start,
                end: start + 3
            }]
        );
    }
}
