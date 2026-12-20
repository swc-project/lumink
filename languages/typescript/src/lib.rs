//! JavaScript, JSX, TypeScript, TSX, JSON and JSONC from one shared frontend.

use lumink_core::{Language, LanguageMetadata, Mode, SemanticToken, SyntaxMode, TokenStreams};

macro_rules! vocabulary {
    ($kind:ident, $visibility:vis $names:ident, {$($variant:ident => $name:literal),+ $(,)?}) => {
        #[repr(u32)]
        #[derive(Clone, Copy)]
        $visibility enum $kind { $($variant),+ }
        $visibility const $names: &[&str] = &[$($name),+];
    };
}

mod ast;
mod collect;
mod input;
mod jsx;
mod semantic;
mod semantic_scope_defaults;
mod syntax;
mod token_index;
mod vscode;
mod walk;

use input::Profile;

// Concrete entry points share request selection without exposing a mutable dialect.
macro_rules! language {
    ($name:ident, $profile:ident, $description:literal) => {
        #[doc = $description]
        #[derive(Clone, Copy)]
        pub struct $name {
            builtins: bool,
        }
        impl Default for $name {
            fn default() -> Self {
                Self { builtins: true }
            }
        }
        impl $name {
            /// Disable library facts while retaining language intrinsics.
            #[must_use]
            pub const fn without_builtins() -> Self {
                Self { builtins: false }
            }
        }
        impl Language for $name {
            type Error = TypeScriptError;
            fn metadata(&self) -> &'static LanguageMetadata {
                Profile::$profile.metadata()
            }
            fn collect_tokens(
                &mut self,
                source: &str,
                mode: Mode,
            ) -> Result<TokenStreams, Self::Error> {
                if mode == Mode::SemanticOnly {
                    return Err(TypeScriptError::UnsupportedMode);
                }
                collect::collect_token_streams(
                    source,
                    Profile::$profile,
                    self.builtins,
                    mode,
                    SyntaxMode::Zed,
                )
            }
            fn collect_semantic_tokens(
                &mut self,
                source: &str,
            ) -> Result<Vec<SemanticToken>, Self::Error> {
                collect::collect_token_streams(
                    source,
                    Profile::$profile,
                    self.builtins,
                    Mode::SemanticOnly,
                    SyntaxMode::Zed,
                )
                .map(TokenStreams::into_semantic_tokens)
            }
            fn collect_vscode_tokens(
                &mut self,
                source: &str,
                mode: Mode,
            ) -> Option<Result<TokenStreams, Self::Error>> {
                Some(collect::collect_token_streams(
                    source,
                    Profile::$profile,
                    self.builtins,
                    mode,
                    SyntaxMode::Vscode,
                ))
            }
        }
    };
}

language!(
    TypeScript,
    TypeScript,
    "TypeScript highlighting with a partial ECMAScript builtin environment."
);
language!(
    Tsx,
    Tsx,
    "TypeScript with JSX; canonical language ID: typescriptreact."
);
language!(
    JavaScript,
    JavaScript,
    "JavaScript with content-based module/script detection."
);
language!(
    Jsx,
    Jsx,
    "JavaScript with JSX; canonical language ID: javascriptreact."
);
language!(
    Json,
    Json,
    "Recovering JSON highlighting through the JavaScript expression frontend."
);
language!(
    Jsonc,
    Jsonc,
    "Recovering JSON with comments through the JavaScript expression frontend."
);

#[derive(Debug)]
pub enum TypeScriptError {
    UnsupportedMode,
    SourceTooLarge,
    Syntax(lumink_core::InvalidOutput),
}

impl std::fmt::Display for TypeScriptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Syntax(error) => write!(f, "syntax output: {error}"),
            Self::UnsupportedMode => f.write_str("this frontend requires syntax highlighting"),
            Self::SourceTooLarge => f.write_str("source exceeds the SWC byte range"),
        }
    }
}
impl std::error::Error for TypeScriptError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Syntax(error) => Some(error),
            _ => None,
        }
    }
}
