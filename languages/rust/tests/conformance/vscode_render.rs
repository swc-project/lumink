use lumink_core::{
    Language, LanguageMetadata, Mode, Style, StylePatch, SyntaxMode, Theme, TokenStreams,
    VscodeSyntax, render_ansi, render_html, tokenize_with_syntax,
};
use lumink_language_rust::Rust;
use lumink_theme_compiler::ThemeSource;

const SOURCE: &str = "#[derive(Debug)]\nfn paint(mut value: u8) -> u8 { paint(value) }\n";

struct SyntaxOnly(Option<VscodeSyntax>);

impl Language for SyntaxOnly {
    type Error = std::convert::Infallible;

    fn metadata(&self) -> &'static LanguageMetadata {
        Rust.metadata()
    }

    fn collect_tokens(&mut self, _: &str, _: Mode) -> Result<TokenStreams, Self::Error> {
        unreachable!()
    }

    fn collect_vscode_tokens(
        &mut self,
        _: &str,
        _mode: Mode,
    ) -> Option<Result<TokenStreams, Self::Error>> {
        Some(Ok(TokenStreams::Vscode {
            syntax: self.0.take().unwrap(),
            semantic: Vec::new(),
        }))
    }
}

fn theme(underline: bool) -> Vec<u8> {
    let mut source: serde_json::Value =
        serde_json::from_str(include_str!("../inputs/themes/context-theme.json")).unwrap();
    if !underline {
        source["syntax"]
            .as_object_mut()
            .unwrap()
            .remove("markup.underline");
    }
    ThemeSource::from_json(&serde_json::to_vec(&source).unwrap())
        .unwrap()
        .compile()
        .unwrap()
}

#[test]
fn preserves_every_installed_rust_analyzer_semantic_scope_default() {
    let reference: serde_json::Value =
        serde_json::from_str(include_str!("../inputs/themes/semantic-defaults.json")).unwrap();
    let scopes = reference["semanticTokenScopes"][0]["scopes"]
        .as_object()
        .unwrap();
    let defaults: Vec<_> = Rust
        .metadata()
        .semantic_fallbacks
        .iter()
        .filter(|rule| rule.syntax == SyntaxMode::Vscode)
        .collect();
    assert_eq!(defaults.len(), scopes.len());
    for (actual, (selector, expected)) in defaults.into_iter().zip(scopes) {
        let mut fields = selector.split('.');
        let kind = fields.next().unwrap();
        assert_eq!(actual.kind, (kind != "*").then_some(kind));
        assert_eq!(actual.modifiers, fields.collect::<Vec<_>>());
        assert_eq!(
            actual.styles,
            expected
                .as_array()
                .unwrap()
                .iter()
                .map(|value| value.as_str().unwrap())
                .collect::<Vec<_>>()
        );
        assert_eq!(actual.style, StylePatch::default());
    }
}

#[test]
fn composes_context_selectors_semantics_and_theme_controlled_mutable_defaults() {
    let TokenStreams::Vscode { syntax, .. } = Rust
        .collect_vscode_tokens(SOURCE, Mode::Combined)
        .unwrap()
        .unwrap()
    else {
        unreachable!()
    };
    let syntax = tokenize_with_syntax(
        &mut SyntaxOnly(Some(syntax)),
        SOURCE,
        Mode::Combined,
        SyntaxMode::Vscode,
    )
    .unwrap();
    let combined =
        tokenize_with_syntax(&mut Rust, SOURCE, Mode::Combined, SyntaxMode::Vscode).unwrap();
    let bytes = theme(true);
    let theme = Theme::from_bytes(&bytes).unwrap();
    assert_eq!(theme.syntax_mode(), SyntaxMode::Vscode);
    let prepared = theme.prepare(combined.metadata());
    let plain = prepared.compose_document(&syntax).unwrap();
    let styled = prepared.compose_document(&combined).unwrap();
    let at = |document: &lumink_core::StyledDocument<'_>, offset: usize| {
        document
            .spans()
            .iter()
            .find(|span| span.range.contains(&offset))
            .unwrap()
            .style
    };
    let declaration = SOURCE.find("paint").unwrap();
    let call = SOURCE.rfind("paint").unwrap();
    let parameter = SOURCE.find("value").unwrap();
    let derived = SOURCE.find("Debug").unwrap();
    let number = SOURCE.find("u8").unwrap();
    assert_eq!(at(&plain, declaration).foreground, Some([16, 32, 48, 255]));
    assert_eq!(at(&plain, call).foreground, Some([32, 48, 64, 255]));
    assert_eq!(at(&plain, derived).foreground, Some([48, 64, 80, 255]));
    assert_eq!(at(&plain, number).foreground, Some([64, 80, 96, 255]));
    assert_eq!(
        at(&styled, declaration).foreground,
        Some([96, 112, 128, 255])
    );
    assert_eq!(
        at(&styled, parameter).foreground,
        Some([112, 128, 144, 255])
    );
    assert_eq!(at(&styled, parameter).underline, Some(true));
    assert_eq!(at(&plain, parameter).underline, None);
    let mut end = 0;
    for span in styled.spans() {
        assert_eq!(span.range.start, end);
        end = span.range.end;
    }
    assert_eq!(end, SOURCE.len());
    assert!(render_html(&styled).contains("text-decoration-line:underline;"));
    assert!(render_ansi(&styled).contains("38;2;96;112;128m"));

    let bytes = self::theme(false);
    let theme = Theme::from_bytes(&bytes).unwrap();
    let prepared = theme.prepare(combined.metadata());
    let unmarked = prepared.compose_document(&combined).unwrap();
    assert_eq!(
        at(&unmarked, parameter),
        Style {
            underline: None,
            ..at(&styled, parameter)
        }
    );
}
