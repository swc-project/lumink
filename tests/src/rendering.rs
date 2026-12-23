use lumink_core::{
    Highlighter, Language, SyntaxMode, Theme, render_ansi, render_html, tokenize_with_syntax,
};
use std::fmt::Debug;

pub fn check<L: Language>(language: &mut L, source: &str)
where
    L::Error: Debug,
{
    let metadata = language.metadata();
    for (syntax, bytes) in [
        (SyntaxMode::Zed, lumink_themes::github_dark()),
        (SyntaxMode::Vscode, crate::themes::github_dark_vscode()),
    ] {
        let theme = Theme::from_bytes(bytes).unwrap();
        assert_eq!(theme.syntax_mode(), syntax);
        let prepared = theme.prepare(metadata);
        for &mode in metadata.modes {
            let tokens = tokenize_with_syntax(language, source, mode, syntax).unwrap();
            let styled = prepared.compose_document(&tokens).unwrap();
            let mut cursor = 0;
            for span in styled.spans() {
                assert_eq!(span.range.start, cursor);
                assert!(!source[span.range.clone()].is_empty());
                cursor = span.range.end;
            }
            assert_eq!(cursor, source.len());
            let mut highlighter = Highlighter::with_mode(&mut *language, &theme, mode).unwrap();
            assert_eq!(
                highlighter.highlight_html(source).unwrap(),
                render_html(&styled)
            );
            assert_eq!(
                highlighter.highlight_ansi(source).unwrap(),
                render_ansi(&styled)
            );
        }
    }
}
