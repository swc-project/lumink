use std::convert::Infallible;

use lumink_core::{
    ByteRange, Language, LanguageMetadata, Mode, PositionEncoding, SemanticToken, Style,
    SyntaxMode, Theme, TokenStreams, VscodeSyntaxBuilder, encode_semantic_tokens, render_ansi,
    render_html, tokenize, tokenize_with_syntax,
};
use lumink_language_lua::Lua;
use lumink_theme_compiler::ThemeSource;

const SOURCE: &str = include_str!("../inputs/syntax/theme.lua");

struct Reference {
    semantic: Vec<SemanticToken>,
}

impl Language for Reference {
    type Error = Infallible;

    fn metadata(&self) -> &'static LanguageMetadata {
        Lua::default().metadata()
    }

    fn collect_tokens(&mut self, _: &str, mode: Mode) -> Result<TokenStreams, Self::Error> {
        Ok(match mode {
            Mode::SyntaxOnly | Mode::Combined => TokenStreams::Zed {
                captures: Vec::new(),
                semantic: self.semantic.clone(),
            },
            Mode::SemanticOnly => TokenStreams::SemanticOnly {
                semantic: self.semantic.clone(),
            },
        })
    }

    fn collect_vscode_tokens(
        &mut self,
        source: &str,
        _mode: Mode,
    ) -> Option<Result<TokenStreams, Self::Error>> {
        let mut builder = VscodeSyntaxBuilder::new();
        for row in include_str!("../snapshots/textmate/syntax/theme.lua.tsv")
            .lines()
            .filter(|row| !row.starts_with('#'))
        {
            let mut fields = row.split('\t');
            let start = fields.next().unwrap().parse().unwrap();
            let end = fields.next().unwrap().parse().unwrap();
            builder.push_run(ByteRange { start, end }, &fields.collect::<Vec<_>>());
        }
        let syntax = builder.finish(source).unwrap();
        Some(Ok(TokenStreams::Vscode {
            syntax,
            semantic: self.semantic.clone(),
        }))
    }
}

#[test]
fn a_compiled_vscode_theme_combines_parent_selectors_with_semantic_styles() {
    let bytes = ThemeSource::from_json(include_bytes!("../inputs/themes/context-theme.json"))
        .unwrap()
        .compile()
        .unwrap();
    let theme = Theme::from_bytes(&bytes).unwrap();
    assert_eq!(theme.syntax_mode(), SyntaxMode::Vscode);
    let mut language = Lua::default();
    let native =
        tokenize_with_syntax(&mut language, SOURCE, Mode::Combined, theme.syntax_mode()).unwrap();
    let zed = tokenize(&mut language, SOURCE, Mode::Combined).unwrap();
    assert_eq!(native.semantic_tokens(), zed.semantic_tokens());
    for encoding in [PositionEncoding::Utf8, PositionEncoding::Utf16] {
        assert_eq!(
            encode_semantic_tokens(&native, encoding),
            encode_semantic_tokens(&zed, encoding)
        );
    }
    let prepared = theme.prepare(native.metadata());
    assert!(prepared.compose_document(&zed).is_err());
    let styled = prepared.compose_document(&native).unwrap();
    let mut reference = Reference {
        semantic: native.semantic_tokens().to_vec(),
    };
    let oracle =
        tokenize_with_syntax(&mut reference, SOURCE, Mode::Combined, SyntaxMode::Vscode).unwrap();
    let oracle = prepared.compose_document(&oracle).unwrap();
    assert_eq!(styled.spans(), oracle.spans());
    assert_eq!(render_html(&styled), render_html(&oracle));
    assert_eq!(render_ansi(&styled), render_ansi(&oracle));

    let mut spans = styled.spans().iter();
    let mut end = 0;
    for row in include_str!("expectations/context-theme.tsv")
        .lines()
        .filter(|row| !row.starts_with('#'))
    {
        let mut fields = row.split('\t');
        let start = fields.next().unwrap().parse().unwrap();
        assert_eq!(start, end, "reference must cover the entire source");
        end = fields.next().unwrap().parse().unwrap();
        let color = fields.next().unwrap().strip_prefix('#').unwrap();
        let rgb = u32::from_str_radix(color, 16).unwrap().to_be_bytes();
        let style = Style {
            foreground: Some([rgb[1], rgb[2], rgb[3], 255]),
            underline: (fields.next() == Some("true")).then_some(true),
            ..Style::default()
        };
        let span = spans.next().expect("missing styled span");
        assert_eq!(span.range, start..end);
        assert_eq!(
            span.style,
            style,
            "bytes {start}..{end}: {:?}",
            &SOURCE[start..end]
        );
    }
    assert!(spans.next().is_none());
    assert_eq!(end, SOURCE.len());
    assert!(render_html(&styled).contains("text-decoration-line:underline;"));
    assert!(render_ansi(&styled).contains("38;2;96;112;128m"));
}
