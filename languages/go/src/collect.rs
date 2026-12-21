//! Project each source token into the selected streams using shared declaration facts.

use lumink_core::{Mode, SemanticToken, SyntaxMode, TokenStreams};
use lumink_parser_go::{self as parser, ParseOptions, Token};

use crate::semantic::{self, Kind};
use crate::{GoError, syntax, vscode};

pub(super) fn collect(
    source: &str,
    mode: Mode,
    syntax: SyntaxMode,
) -> Result<TokenStreams, GoError> {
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
    let parsed = parser::collect(
        source,
        ParseOptions {
            reductions: SEMANTIC,
        },
    )
    .map_err(|parser::ParseError::SourceTooLarge| GoError::SourceTooLarge)?;
    let (tokens, facts) = if SEMANTIC {
        let (tokens, facts) = semantic::resolve(source, parsed);
        (tokens, Some(facts))
    } else {
        (parsed.tokens, None)
    };
    let mut syntax = S::default();
    syntax.begin_tokens(source, tokens.len());
    let semantic = if let Some(facts) = facts {
        let mut semantic = semantic::Projection::new(source, &facts);
        for (id, token) in tokens.iter().enumerate() {
            let info = facts.for_token(id, token.kind);
            semantic.token(token, info);
            syntax.token(source, token, info.builtin());
        }
        semantic.finish()
    } else {
        for token in &tokens {
            syntax.token(source, token, None);
        }
        Vec::new()
    };
    drop(tokens);
    syntax.finish(source, semantic)
}

/// Only the selected vocabulary allocates syntax output.
trait SyntaxProjection: Default {
    fn begin_tokens(&mut self, _source: &str, _token_count: usize) {}
    fn token(&mut self, source: &str, token: &Token, builtin: Option<Kind>);
    fn finish(self, source: &str, semantic: Vec<SemanticToken>) -> Result<TokenStreams, GoError>;
}

impl SyntaxProjection for () {
    fn token(&mut self, _: &str, _: &Token, _: Option<Kind>) {}

    fn finish(self, _: &str, semantic: Vec<SemanticToken>) -> Result<TokenStreams, GoError> {
        Ok(TokenStreams::SemanticOnly { semantic })
    }
}

impl SyntaxProjection for syntax::Projection {
    fn begin_tokens(&mut self, _: &str, token_count: usize) {
        self.begin_tokens(token_count);
    }

    #[inline(always)]
    fn token(&mut self, source: &str, token: &Token, builtin: Option<Kind>) {
        self.token(source, token, builtin);
    }

    fn finish(self, _: &str, semantic: Vec<SemanticToken>) -> Result<TokenStreams, GoError> {
        Ok(TokenStreams::Zed {
            captures: self.finish(),
            semantic,
        })
    }
}

impl SyntaxProjection for vscode::Projection {
    fn begin_tokens(&mut self, source: &str, _: usize) {
        self.begin_tokens(source);
    }

    fn token(&mut self, source: &str, token: &Token, _: Option<Kind>) {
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
        let parsed = parser::collect(source, ParseOptions { reductions: true }).unwrap();
        let (tokens, facts) = semantic::resolve(source, parsed);
        let mut zed = syntax::Projection::default();
        let mut textmate = vscode::Projection::default();
        zed.begin_tokens(tokens.len());
        textmate.begin_tokens(source);
        for (id, token) in tokens.iter().enumerate() {
            let info = facts.for_token(id, token.kind);
            zed.token(source, token, info.builtin());
            textmate.token(source, token);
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
