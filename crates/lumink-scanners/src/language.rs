//! Give each language its own type while sharing one scan per projection
//! across all dialects of the same family.

use lumink_core::{InvalidOutput, LanguageMetadata, Legend, Mode};

pub(crate) const fn metadata(id: &'static str, names: &'static [&'static str]) -> LanguageMetadata {
    LanguageMetadata::new(
        id,
        names,
        Legend {
            token_types: &[],
            token_modifiers: &[],
        },
        &[Mode::SyntaxOnly, Mode::Combined],
    )
}

pub(crate) fn check(source: &str, mode: Mode) -> Result<(), InvalidOutput> {
    if mode == Mode::SemanticOnly {
        return Err(InvalidOutput::UnsupportedMode(mode));
    }
    u32::try_from(source.len()).map_err(|_| InvalidOutput::SourceTooLarge)?;
    Ok(())
}

macro_rules! languages {
    ($(@$host:ident)? $(#[$doc:meta])* struct $name:ident => $id:literal;) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
        pub struct $name;

        $crate::languages!(@impl [$($host)?] $name; $name, $name, $id);
    };
    ($(@$host:ident)? $(#[$desc:meta])* $vis:vis enum $family:ident {
        $($(#[$doc:meta])* $module:ident::$name:ident $(=> $id:literal)?),+ $(,)?
    }) => {
        $(#[$desc])*
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        $vis enum $family { $($name),+ }

        $(
            $(#[$doc])*
            pub mod $module {
                $(#[$doc])*
                #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
                pub struct $name;
            }
        )+

        $crate::languages!(@impl [$($host)?] $family;
            $($module::$name, $family::$name, $crate::languages!(@id $module $($id)?));+
        );
    };
    (@id $module:ident) => { stringify!($module) };
    (@id $module:ident $id:literal) => { $id };
    (@impl $host:tt $profile:ident; $($ty:path, $lang:path, $id:expr);+) => {
        fn project(
            lang: $profile, source: &str, mode: lumink_core::Mode, syntax: lumink_core::SyntaxMode,
            regions: Option<&mut $crate::projection::Regions>,
        ) -> Result<lumink_core::TokenStreams, lumink_core::InvalidOutput> {
            use $crate::projection::{Zed, Vscode};
            $crate::language::check(source, mode)?;
            match syntax {
                lumink_core::SyntaxMode::Zed => {
                    let mut sink = Zed::new(source, regions, |part| {
                        zed(lang, part).map(|kind| lumink_core::CaptureId(kind as u32))
                    });
                    scan(lang, source, &mut sink);
                    Ok(sink.finish())
                }
                lumink_core::SyntaxMode::Vscode => {
                    let mut sink = Vscode::new(source, root(lang), regions, |part| vscode(lang, part));
                    scan(lang, source, &mut sink);
                    sink.finish(source)
                }
            }
        }

        $(
            impl lumink_core::Language for $ty {
                type Error = lumink_core::InvalidOutput;

                fn metadata(&self) -> &'static lumink_core::LanguageMetadata {
                    static META: lumink_core::LanguageMetadata = $crate::language::metadata($id, NAMES);
                    &META
                }

                fn collect_tokens(
                    &mut self, source: &str, mode: lumink_core::Mode,
                ) -> Result<lumink_core::TokenStreams, Self::Error> {
                    project($lang, source, mode, lumink_core::SyntaxMode::Zed, None)
                }

                fn collect_vscode_tokens(
                    &mut self, source: &str, mode: lumink_core::Mode,
                ) -> Option<Result<lumink_core::TokenStreams, Self::Error>> {
                    Some(project($lang, source, mode, lumink_core::SyntaxMode::Vscode, None))
                }

                $crate::languages!(@embedded $host $lang);

                fn collect_semantic_tokens(
                    &mut self, _: &str,
                ) -> Result<Vec<lumink_core::SemanticToken>, Self::Error> {
                    Err(lumink_core::InvalidOutput::UnsupportedMode(lumink_core::Mode::SemanticOnly))
                }
            }
        )+
    };
    (@embedded [] $lang:path) => {};
    (@embedded [host] $lang:path) => {
        fn collect_embedded_tokens<'s>(
            &mut self, source: &'s str, mode: lumink_core::Mode, syntax: lumink_core::SyntaxMode,
        ) -> Option<Result<lumink_core::LanguageOutput<'s>, Self::Error>> {
            let mut embedded = Vec::new();
            let result = project($lang, source, mode, syntax, Some(&mut embedded));
            Some(result.map(|tokens| lumink_core::LanguageOutput { tokens, embedded }))
        }
    };
}

pub(crate) use languages;
