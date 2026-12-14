//! Recolor one source document as the user selects different themes.
//! Run with `cargo run -p lumink-preview --example theme_switch`.

use std::error::Error;

use lumink::go::Go;
use lumink::{
    ColorPatch, Language, Mode, PreparedTheme, StylePatch, StyledDocument, SyntaxMode, Theme,
    TokenizedDocument, VscodeSelector, render_ansi, tokenize_with_syntax,
};

#[cfg(test)]
mod tests;

struct Preview<'source, L> {
    source: &'source str,
    language: L,
    zed: Option<TokenizedDocument<'source>>,
    textmate: Option<TokenizedDocument<'source>>,
}

impl<'source, L: Language> Preview<'source, L>
where
    L::Error: Error + 'static,
{
    fn new(source: &'source str, language: L) -> Self {
        Self {
            source,
            language,
            zed: None,
            textmate: None,
        }
    }

    fn restyle(
        &mut self,
        theme: &PreparedTheme<'_>,
    ) -> Result<StyledDocument<'source>, Box<dyn Error>> {
        let syntax = theme.syntax_mode();
        let slot = match syntax {
            SyntaxMode::Zed => &mut self.zed,
            SyntaxMode::Vscode => &mut self.textmate,
        };
        let document = match slot {
            Some(document) => document,
            None => slot.insert(tokenize_with_syntax(
                &mut self.language,
                self.source,
                Mode::default(),
                syntax,
            )?),
        };
        Ok(theme.compose_document(document)?)
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let source = "package sample\n\nfunc answer() int { return 42 }\n";
    let mut preview = Preview::new(source, Go);
    let metadata = preview.language.metadata();
    let dark = Theme::from_bytes(lumink_themes::github_dark_default())?.prepare(metadata);
    let light = Theme::from_bytes(lumink_themes::github_light_default())?.prepare(metadata);
    let textmate = Theme {
        vscode_syntax: Some(vec![(
            VscodeSelector::parse("source.go keyword")?,
            StylePatch {
                foreground: ColorPatch::Set([240, 165, 80, 255]),
                ..StylePatch::default()
            },
        )]),
        ..Theme::default()
    }
    .prepare(metadata);

    for (name, theme) in [
        ("GitHub Dark", &dark),
        ("GitHub Light", &light),
        ("TextMate", &textmate),
        ("GitHub Dark", &dark),
    ] {
        println!("{name}");
        print!("{}", render_ansi(&preview.restyle(theme)?));
    }
    Ok(())
}
