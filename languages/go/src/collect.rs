//! Project each source token into the selected streams using shared declaration facts.

use gosyn::LexicalToken;
use gosyn::ast::File;
use lumink_core::{Mode, SemanticToken, SyntaxMode, TokenStreams};

use crate::semantic::{self, TokenFacts};
use crate::{GoError, context::TypeContext, syntax, vscode};

/// Original lexer identity with its range converted to UTF-8 exactly once.
#[derive(Clone, Copy)]
pub(super) struct SourceToken<'a> {
    pub(super) lexical: &'a LexicalToken,
    pub(super) start: u32,
    pub(super) end: u32,
}

/// Convert native scalar positions without a position table for ASCII input.
enum SourceOffsets {
    Ascii,
    Unicode(Vec<u32>),
}

impl SourceOffsets {
    fn new(source: &str) -> Self {
        if source.is_ascii() {
            Self::Ascii
        } else {
            Self::Unicode(
                source
                    .char_indices()
                    .map(|(offset, _)| offset as u32)
                    .chain(std::iter::once(source.len() as u32))
                    .collect(),
            )
        }
    }

    fn byte(&self, scalar: usize) -> u32 {
        match self {
            Self::Ascii => scalar as u32,
            Self::Unicode(offsets) => offsets[scalar],
        }
    }

    fn token<'a>(&self, lexical: &'a LexicalToken) -> SourceToken<'a> {
        SourceToken {
            lexical,
            start: self.byte(lexical.start),
            end: self.byte(lexical.end),
        }
    }
}

pub(super) fn collect(
    source: &str,
    mode: Mode,
    syntax: SyntaxMode,
) -> Result<TokenStreams, GoError> {
    u32::try_from(source.len()).map_err(|_| GoError::SourceTooLarge)?;
    let tokens =
        gosyn::tokenize_source(source).map_err(|error| GoError::Lexical(error.to_string()))?;
    match (mode, syntax) {
        (Mode::Standalone, _) => collect_selected::<()>(source, tokens),
        (Mode::Combined, SyntaxMode::Zed) => collect_selected::<syntax::Projection>(source, tokens),
        (Mode::Combined, SyntaxMode::Vscode) => {
            collect_selected::<vscode::Projection>(source, tokens)
        }
    }
}

fn collect_selected<S: SyntaxProjection>(
    source: &str,
    tokens: Vec<LexicalToken>,
) -> Result<TokenStreams, GoError> {
    let (facts, mut syntax) = {
        // The published parser accepts source rather than lexical tokens. Keep
        // lexical validation first so malformed input retains its error category.
        let file =
            gosyn::parse_source(source).map_err(|error| GoError::Parse(error.to_string()))?;
        let (facts, context) = semantic::analyze(&file);
        let syntax = S::collect(&file, &facts, context);
        // No AST identity or query state escapes into original-token projection.
        (facts, syntax)
    };
    // gosyn reports Unicode scalar positions. Preserve the original bytes,
    // including CRLF and non-ASCII identifiers, in both output streams.
    let offsets = SourceOffsets::new(source);
    syntax.begin_tokens(source, tokens.len());
    let mut semantic = semantic::Projection::new(source, &facts);
    for lexical in &tokens {
        let token = offsets.token(lexical);
        let token_facts = facts.for_token(lexical);
        semantic.token(token, token_facts);
        syntax.token(source, token, token_facts);
    }
    let semantic = semantic.finish();
    // Scope construction and token projection are complete. In particular,
    // TextMate scope normalization no longer needs any of these inventories.
    drop(facts);
    drop(offsets);
    drop(tokens);
    syntax.finish(source, semantic)
}

/// Only the chosen syntax vocabulary builds roles or materializes output.
trait SyntaxProjection: Sized {
    fn collect(file: &File, facts: &semantic::Facts, context: TypeContext) -> Self;
    fn begin_tokens(&mut self, _source: &str, _token_count: usize) {}
    fn token(&mut self, source: &str, token: SourceToken<'_>, facts: TokenFacts<'_>);
    fn finish(self, source: &str, semantic: Vec<SemanticToken>) -> Result<TokenStreams, GoError>;
}

impl SyntaxProjection for () {
    fn collect(_: &File, _: &semantic::Facts, _: TypeContext) {}

    fn token(&mut self, _: &str, _: SourceToken<'_>, _: TokenFacts<'_>) {}

    fn finish(self, _: &str, semantic: Vec<SemanticToken>) -> Result<TokenStreams, GoError> {
        Ok(TokenStreams::Standalone { semantic })
    }
}

impl SyntaxProjection for syntax::Projection {
    fn collect(file: &File, facts: &semantic::Facts, context: TypeContext) -> Self {
        Self::collect(file, facts, context)
    }

    fn begin_tokens(&mut self, _: &str, token_count: usize) {
        self.begin_tokens(token_count);
    }

    fn token(&mut self, _: &str, token: SourceToken<'_>, facts: TokenFacts<'_>) {
        self.token(token, facts.is_builtin());
    }

    fn finish(self, _: &str, semantic: Vec<SemanticToken>) -> Result<TokenStreams, GoError> {
        Ok(TokenStreams::Combined {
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

    fn token(&mut self, source: &str, token: SourceToken<'_>, facts: TokenFacts<'_>) {
        self.token(source, token, facts.is_import());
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

    #[test]
    fn import_names_and_format_verbs_use_utf8_ranges_after_unicode() {
        let source =
            "package 示例\r\nimport \"fmt\"\r\nvar 消息 = fmt.Sprintf(\"你好%s\", \"世界\")";
        let tokens = collect(source, Mode::Standalone, SyntaxMode::Zed)
            .unwrap()
            .into_semantic_tokens();
        let classification = |text: &str| {
            let start = source.find(text).unwrap() as u32;
            let range = start..start + text.len() as u32;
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
        let file = gosyn::parse_source(source).unwrap();
        let (facts, context) = semantic::analyze(&file);
        let mut zed = syntax::Projection::collect(&file, &facts, context);
        let mut textmate = vscode::Projection::collect(&file);
        let tokens = gosyn::tokenize_source(source).unwrap();
        let offsets = SourceOffsets::new(source);
        zed.begin_tokens(tokens.len());
        textmate.begin_tokens(source);
        for lexical in &tokens {
            let token = offsets.token(lexical);
            let token_facts = facts.for_token(lexical);
            SyntaxProjection::token(&mut zed, source, token, token_facts);
            SyntaxProjection::token(&mut textmate, source, token, token_facts);
        }

        let first_range = |name: &str| {
            let start = source.find(name).unwrap() as u32;
            start..start + name.len() as u32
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
}
