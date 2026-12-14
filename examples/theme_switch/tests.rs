use super::*;
use lumink::{LanguageMetadata, TokenStreams};

#[derive(Default)]
struct CountingGo {
    zed: usize,
    textmate: usize,
}

impl Language for CountingGo {
    type Error = <Go as Language>::Error;

    fn metadata(&self) -> &'static LanguageMetadata {
        Go.metadata()
    }

    fn collect_tokens(&mut self, source: &str, mode: Mode) -> Result<TokenStreams, Self::Error> {
        self.zed += 1;
        Go.collect_tokens(source, mode)
    }

    fn collect_vscode_tokens(
        &mut self,
        source: &str,
        mode: Mode,
    ) -> Option<Result<TokenStreams, Self::Error>> {
        self.textmate += 1;
        Go.collect_vscode_tokens(source, mode)
    }
}

#[test]
fn switching_palettes_collects_each_vocabulary_only_on_first_use() {
    let source = "package sample\n";
    let mut preview = Preview::new(source, CountingGo::default());
    let keyword = |syntax, color| {
        let mut theme = Theme::default();
        let style = StylePatch {
            foreground: ColorPatch::Set(color),
            ..StylePatch::default()
        };
        match syntax {
            SyntaxMode::Zed => {
                theme.styles.insert("keyword", style);
            }
            SyntaxMode::Vscode => {
                theme.vscode_syntax = Some(vec![(
                    VscodeSelector::parse("source.go keyword").unwrap(),
                    style,
                )]);
            }
        }
        theme.prepare(Go.metadata())
    };
    let red = [255, 0, 0, 255];
    let blue = [0, 0, 255, 255];
    let zed_red = keyword(SyntaxMode::Zed, red);
    let zed_blue = keyword(SyntaxMode::Zed, blue);
    let tm_red = keyword(SyntaxMode::Vscode, red);
    let tm_blue = keyword(SyntaxMode::Vscode, blue);

    for (theme, color, calls) in [
        (&zed_red, red, (1, 0)),
        (&zed_blue, blue, (1, 0)),
        (&tm_red, red, (1, 1)),
        (&tm_blue, blue, (1, 1)),
        (&zed_red, red, (1, 1)),
    ] {
        let styled = preview.restyle(theme).unwrap();
        let package = &styled.spans()[0];
        assert_eq!(&source[package.range.clone()], "package");
        assert_eq!(package.style.foreground, Some(color));
        assert_eq!((preview.language.zed, preview.language.textmate), calls);
    }
}
