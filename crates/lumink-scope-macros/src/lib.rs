//! Build a dense, per-adapter vocabulary for VS Code scope stacks.
//!
//! Each adapter calls [`scope_catalog!`] in its root projection module and
//! imports `scope_ids::{Builder, Scopes, scopes}`. A child module imports
//! `super::scopes` and writes `scopes!("source.go")` at the point of use.
//! IDs are local to this build. The public stack contains the original names.

mod source;
#[cfg(test)]
mod tests;

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    path::PathBuf,
};

use proc_macro::TokenStream;
use proc_macro2::TokenStream as Tokens;
use quote::quote;
use syn::{
    Error, Ident, LitStr, Path, Result, Token, braced,
    parse::{Parse, ParseStream},
    parse_macro_input,
    punctuated::Punctuated,
};

use source::Sources;

mod kw {
    syn::custom_keyword!(profiles);
}

struct Catalog {
    module: Path,
    profiles: Option<(Path, Vec<Profile>)>,
}

struct Profile {
    field: Ident,
    suffix: Option<(String, String)>,
}

impl Parse for Catalog {
    fn parse(input: ParseStream) -> Result<Self> {
        let module = input.parse()?;
        if input.is_empty() {
            return Ok(Self {
                module,
                profiles: None,
            });
        }
        input.parse::<Token![;]>()?;
        input.parse::<kw::profiles>()?;
        let ty = input.parse()?;
        let fields;
        braced!(fields in input);
        let variants = Punctuated::<Profile, Token![,]>::parse_terminated(&fields)?;
        if variants.is_empty() {
            return Err(fields.error("expected at least one scope profile"));
        }
        Ok(Self {
            module,
            profiles: Some((ty, variants.into_iter().collect())),
        })
    }
}

impl Parse for Profile {
    fn parse(input: ParseStream) -> Result<Self> {
        let field = input.parse()?;
        let suffix = if input.peek(Token![:]) {
            input.parse::<Token![:]>()?;
            let old = input.parse::<LitStr>()?;
            if old.value().is_empty() {
                return Err(Error::new(old.span(), "empty suffix"));
            }
            input.parse::<Token![=>]>()?;
            Some((old.value(), input.parse::<LitStr>()?.value()))
        } else {
            None
        };
        Ok(Self { field, suffix })
    }
}

fn names(literals: &[LitStr], suffix: Option<&(String, String)>) -> Vec<String> {
    literals
        .iter()
        .map(|s| {
            let name = s.value();
            if let Some((old, new)) = suffix
                && let Some(prefix) = name.strip_suffix(old)
            {
                return format!("{prefix}{new}");
            }
            name
        })
        .collect()
}

// Assign single names first. Multi-name IDs retain order and duplicates.
// Both sets are sorted by value so traversal order cannot change a table.
struct Vocabulary {
    names: BTreeMap<String, u16>,
    groups: BTreeMap<Vec<String>, u32>,
}

impl Vocabulary {
    fn new(catalog: &Catalog, sources: &Sources) -> Result<Self> {
        let mut sequences = BTreeSet::new();
        for literals in sources.literals.values() {
            if let Some((_, variants)) = &catalog.profiles {
                for variant in variants {
                    sequences.insert(names(literals, variant.suffix.as_ref()));
                }
            } else {
                sequences.insert(names(literals, None));
            }
        }

        let words: BTreeSet<_> = sequences.iter().flatten().collect();
        if words.len() > u16::MAX as usize || sequences.len() > u32::MAX as usize - words.len() - 1
        {
            return Err(Error::new_spanned(
                &catalog.module,
                "scope vocabulary exceeds the index limits",
            ));
        }
        let names: BTreeMap<_, _> = words
            .into_iter()
            .enumerate()
            .map(|(i, word)| (word.clone(), (i + 1) as u16))
            .collect();
        let groups = sequences
            .into_iter()
            .filter(|seq| seq.len() > 1)
            .enumerate()
            .map(|(i, seq)| (seq, (names.len() + 1 + i) as u32))
            .collect();
        Ok(Self { names, groups })
    }

    fn id(&self, sequence: &[String]) -> u32 {
        match sequence {
            [] => 0,
            [name] => u32::from(self.names[name]),
            _ => self.groups[sequence],
        }
    }
}

fn expand(catalog: Catalog) -> Result<Tokens> {
    let module = &catalog.module;
    let manifest = env::var_os("CARGO_MANIFEST_DIR")
        .ok_or_else(|| Error::new_spanned(module, "expected CARGO_MANIFEST_DIR"))?;
    let base = PathBuf::from(manifest)
        .canonicalize()
        .map_err(|err| Error::new_spanned(module, err))?;
    let sources = Sources::read(&base, module)?;
    let vocabulary = Vocabulary::new(&catalog, &sources)?;

    // Track files read by the macro without embedding source in the output.
    let dependencies = sources.files.iter().map(|file| {
        let relative = file
            .strip_prefix(&base)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        quote! {
            const _: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/", #relative));
        }
    });
    let words = vocabulary.names.keys();
    let rows = vocabulary.groups.keys().map(|group| {
        let numbers = group.iter().map(|s| vocabulary.names[s]);
        quote!(&[#(#numbers),*])
    });
    let arms = sources.literals.values().map(|literals| {
        let resolve = |rule: Option<&(String, String)>| {
            let id = vocabulary.id(&names(literals, rule));
            quote!(#module::scope_ids::Scopes::new(#id))
        };
        let expr = if let Some((ty, variants)) = &catalog.profiles {
            let fields = variants.iter().map(|v| {
                let field = &v.field;
                let value = resolve(v.suffix.as_ref());
                quote!(#field: #value)
            });
            quote!(&#ty { #(#fields),* })
        } else {
            resolve(None)
        };
        if literals.is_empty() {
            quote! { () => { const { #expr } }; }
        } else {
            quote! { (#(#literals),* $(,)?) => { const { #expr } }; }
        }
    });
    let ty = if let Some((name, _)) = &catalog.profiles {
        quote!(&'static #name)
    } else {
        quote!(#module::scope_ids::Scopes)
    };
    Ok(quote! {
        #(#dependencies)*
        mod scope_ids {
            #[derive(Clone, Copy, Debug, Eq, PartialEq)]
            pub(super) struct Vocabulary;

            impl ::lumink_core::ScopeVocabulary for Vocabulary {
                const NAMES: &'static [&'static str] = &["", #(#words),*];
                const GROUPS: &'static [&'static [u16]] = &[#(#rows),*];
            }

            pub(super) type Scopes = ::lumink_core::ScopeSequence<Vocabulary>;
            pub(super) type Builder = ::lumink_core::LayerBuilder<Scopes>;

            // The named constant fails during cargo check, even in unused
            // functions. An editor with a stale catalog still knows the type.
            macro_rules! scopes {
                #(#arms)*
                ($($unregistered:literal),+ $(,)?) => {{
                    const UNREGISTERED: #ty = {
                        $(
                            let name: &str = $unregistered;
                            ::core::assert!(!name.is_empty(), "scope names must be nonempty");
                        )+
                        ::core::panic!("scope sequence missing from this module's catalog")
                    };
                    UNREGISTERED
                }};
            }
            pub(super) use scopes;
        }
    })
}

/// Read a crate-relative module tree and emit its `scope_ids` module.
///
/// Write `scope_catalog!(crate::vscode)` in `src/vscode.rs` or
/// `src/vscode/mod.rs`. A projection shared by multiple languages can add
/// `; profiles crate::vscode::ScopeSet { base, jsx: ".ts" => ".js.jsx" }`
/// to construct a static set of variants at each call.
///
/// Use `scopes!()` for an empty sequence or supply nonempty string literals.
/// Collection sees literal `scopes!` calls on disk before conditional
/// compilation or other macro expansion. All declared module files must be
/// present. Calls introduced by another macro must already be in the table.
#[proc_macro]
pub fn scope_catalog(input: TokenStream) -> TokenStream {
    let catalog = parse_macro_input!(input as Catalog);
    expand(catalog)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}
