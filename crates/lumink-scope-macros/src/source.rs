//! Discover literal calls in the adapter's ordinary Rust source files.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

use proc_macro2::{Span, TokenStream, TokenTree};
use quote::quote;
use syn::{
    Error, Item, LitStr, Path as RustPath, Result, Token, parse::Parser, punctuated::Punctuated,
    spanned::Spanned,
};

#[derive(Default)]
pub(super) struct Sources {
    pub(super) files: BTreeSet<PathBuf>,
    // Preserve the original spelling for macro_rules! matching. Raw and
    // escaped literals can expand to the same ID through separate arms.
    pub(super) literals: BTreeMap<String, Vec<LitStr>>,
}

type Names = Punctuated<LitStr, Token![,]>;

impl Sources {
    // Match only syntax, including invocations nested in another macro. String
    // and comment contents cannot manufacture a scope invocation.
    pub(super) fn collect(&mut self, tokens: TokenStream) {
        let mut name = false;
        let mut bang = false;
        for token in tokens {
            if let TokenTree::Group(group) = &token {
                if bang {
                    self.invocation(group.stream());
                } else {
                    self.collect(group.stream());
                }
            }
            bang = name && matches!(&token, TokenTree::Punct(p) if p.as_char() == '!');
            name = matches!(&token, TokenTree::Ident(id) if id == "scopes");
        }
    }

    // Discovery also sees disabled code. Leave invalid arguments to the
    // generated macro, where rustc has the actual call site and cfg context.
    fn invocation(&mut self, tokens: TokenStream) {
        let Ok(names) = Names::parse_terminated.parse2(tokens) else {
            return;
        };
        if names.iter().any(|name| name.value().is_empty()) {
            return;
        }
        let values: Vec<_> = names.into_iter().collect();
        self.literals
            .insert(quote!(#(#values),*).to_string(), values);
    }

    pub(super) fn read(base: &Path, module: &RustPath) -> Result<Self> {
        let mut components = module.segments.iter();
        if !components.next().is_some_and(|s| s.ident == "crate") || components.len() == 0 {
            return Err(Error::new_spanned(
                module,
                "use a crate-relative module path",
            ));
        }
        let mut dir = base.join("src");
        for segment in components {
            dir.push(segment.ident.to_string().trim_start_matches("r#"));
        }
        let mut sources = Self::default();
        sources.module(base, &dir, module.span())?;
        Ok(sources)
    }

    fn module(&mut self, base: &Path, dir: &Path, span: Span) -> Result<()> {
        let flat = dir.with_extension("rs");
        let nested = dir.join("mod.rs");
        let source = match (flat.is_file(), nested.is_file()) {
            (true, false) => flat,
            (false, true) => nested,
            (false, false) => {
                return Err(Error::new(
                    span,
                    format!("missing module {} or {}", flat.display(), nested.display()),
                ));
            }
            _ => {
                return Err(Error::new(
                    span,
                    format!("ambiguous module {}", dir.display()),
                ));
            }
        };
        self.file(base, &source, dir, span)
    }

    fn file(&mut self, base: &Path, source: &Path, dir: &Path, span: Span) -> Result<()> {
        let fail = |err: &dyn std::fmt::Display| {
            Error::new(span, format!("{}: {}", source.display(), err))
        };
        let path = source.canonicalize().map_err(|err| fail(&err))?;
        if !path.starts_with(base) {
            return Err(fail(&"module outside this crate"));
        }
        if !self.files.insert(path.clone()) {
            return Ok(());
        }
        let text = fs::read_to_string(&path).map_err(|err| fail(&err))?;
        let tokens: TokenStream = text.parse().map_err(|err| fail(&err))?;
        self.collect(tokens.clone());
        // A leaf file only needs tokenization. Let syn handle actual module
        // syntax, including attributes and inline modules, where necessary.
        if !tokens
            .clone()
            .into_iter()
            .any(|token| matches!(token, TokenTree::Ident(i) if i == "mod"))
        {
            return Ok(());
        }
        let file: syn::File = syn::parse2(tokens).map_err(|err| fail(&err))?;
        self.children(base, dir, source.parent().unwrap(), &file.items)
    }

    fn children(&mut self, base: &Path, dir: &Path, paths: &Path, items: &[Item]) -> Result<()> {
        for item in items {
            let Item::Mod(m) = item else { continue };
            let child = dir.join(m.ident.to_string().trim_start_matches("r#"));
            let explicit = module_path(m)?.map(|path| paths.join(path));
            if let Some((_, body)) = &m.content {
                let root = explicit.unwrap_or(child);
                self.children(base, &root, &root, body)?;
            } else if let Some(file) = explicit {
                self.file(base, &file, file.parent().unwrap(), m.ident.span())?;
            } else {
                self.module(base, &child, m.ident.span())?;
            }
        }
        Ok(())
    }
}

fn module_path(module: &syn::ItemMod) -> Result<Option<String>> {
    let Some(attr) = module
        .attrs
        .iter()
        .find(|attr| attr.path().is_ident("path"))
    else {
        return Ok(None);
    };
    match &attr.meta.require_name_value()?.value {
        syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(s),
            ..
        }) => Ok(Some(s.value())),
        _ => Err(Error::new_spanned(attr, "expected a literal module path")),
    }
}
