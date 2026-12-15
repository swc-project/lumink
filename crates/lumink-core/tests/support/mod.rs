use std::convert::Infallible;

use lumink_core::{
    ByteRange, Capture, CaptureId, Language, LanguageMetadata, Legend, Mode, SemanticToken,
    TokenStreams, TokenTypeId,
};

static METADATA: LanguageMetadata = LanguageMetadata {
    language: "test",
    capture_names: &["variable", "variable.parameter", "variable.special"],
    legend: Legend {
        token_types: &["parameter", "class"],
        token_modifiers: &["declaration"],
    },
    modes: &[Mode::SyntaxOnly, Mode::Combined, Mode::SemanticOnly],
    semantic_fallbacks: &[],
};

pub struct Fixture(pub Option<TokenStreams>);

impl Language for Fixture {
    type Error = Infallible;

    fn metadata(&self) -> &'static LanguageMetadata {
        &METADATA
    }

    fn collect_tokens(&mut self, _: &str, _: Mode) -> Result<TokenStreams, Self::Error> {
        Ok(self.0.take().expect("collect_tokens must run once"))
    }
}

pub fn capture(start: u32, end: u32, kind: u32) -> Capture {
    Capture {
        range: ByteRange { start, end },
        kind: CaptureId(kind),
    }
}

pub fn token(start: u32, end: u32, kind: u32, modifiers: u32) -> SemanticToken {
    SemanticToken {
        range: ByteRange { start, end },
        kind: TokenTypeId(kind),
        modifiers,
    }
}
