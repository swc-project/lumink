use std::fs;

use super::{Catalog, Sources, Vocabulary};
use quote::quote;

#[test]
fn ids_follow_values_and_preserve_order_and_multiplicity() {
    let catalog = syn::parse_str::<Catalog>("crate::vscode").unwrap();
    let mut sources = Sources::default();
    sources.collect(quote! {
        let text = r#"scopes!("ignored")"#;
        const FIELD: Scopes = scopes!("b", "a");
        let nested = vec![scopes!(), scopes!("b"), scopes!("a", "a")];
    });
    sources.collect(quote! {
        scopes!("a", "b",);
        scopes!(r"b", "\u{61}");
    });

    let ids = Vocabulary::new(&catalog, &sources).unwrap();
    assert_eq!(sources.literals.len(), 6);
    assert_eq!(ids.names.len(), 2);
    assert_eq!(ids.groups.len(), 3);
    assert_eq!(ids.id(&[]), 0);
    assert_eq!(ids.id(&["a".into()]), 1);
    assert_eq!(ids.id(&["b".into()]), 2);
    assert_eq!(ids.id(&["a".into(), "a".into()]), 3);
    assert_eq!(ids.id(&["a".into(), "b".into()]), 4);
    assert_eq!(ids.id(&["b".into(), "a".into()]), 5);
}

#[test]
fn profiles_only_rename_matching_suffixes() {
    let catalog: Catalog = syn::parse_quote! {
        crate::vscode;
        profiles crate::vscode::ScopeSet {
            typescript,
            jsx: ".ts" => ".js.jsx",
            jsonc: ".json" => ".json.comments",
        }
    };
    let mut sources = Sources::default();
    sources.collect(quote! {
        scopes!("source.ts", "other.ts.constant", "string.json");
    });
    let ids = Vocabulary::new(&catalog, &sources).unwrap();
    assert_eq!(ids.groups.len(), 3);
    for (first, last) in [
        ("source.ts", "string.json"),
        ("source.js.jsx", "string.json"),
        ("source.ts", "string.json.comments"),
    ] {
        let group = vec![first.into(), "other.ts.constant".into(), last.into()];
        assert!(ids.groups.contains_key(&group));
    }
}

#[test]
fn invalid_calls_leave_valid_arms_available_for_expansion() {
    let mut sources = Sources::default();
    sources.collect(quote! {
        scopes!("before");
        scopes!("");
        scopes!("prefix", "");
        scopes!(runtime);
        scopes!(concat!("x", "y"));
        scopes!(,);
        #[cfg(any())]
        const DISABLED: Scopes = scopes!(unknown);
        scopes!("after");
    });
    let catalog = syn::parse_quote!(crate::vscode);
    let ids = Vocabulary::new(&catalog, &sources).unwrap();
    assert_eq!(sources.literals.len(), 2);
    assert_eq!(ids.names["after"], 1);
    assert_eq!(ids.names["before"], 2);
}

#[test]
fn follows_declared_modules_and_path_attributes() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let dir = root.join("src/vscode");
    fs::create_dir_all(dir.join("inline")).unwrap();
    fs::create_dir_all(dir.join("nested")).unwrap();
    fs::write(
        dir.with_extension("rs"),
        r#"
        mod nested;
        mod inline { mod leaf; }
        #[path = "renamed.rs"]
        mod alias;
        const ROOT: Scopes = scopes!("root");
    "#,
    )
    .unwrap();
    fs::write(dir.join("nested/mod.rs"), "mod child;").unwrap();
    fs::write(dir.join("nested/child.rs"), r#"scopes!("child");"#).unwrap();
    fs::write(dir.join("inline/leaf.rs"), r#"scopes!("leaf");"#).unwrap();
    fs::write(root.join("src/renamed.rs"), r#"scopes!("alias");"#).unwrap();
    fs::write(dir.join("unused.rs"), r#"scopes!("unused");"#).unwrap();

    let catalog: Catalog = syn::parse_quote!(crate::vscode);
    let sources = Sources::read(&root, &catalog.module).unwrap();
    assert_eq!(sources.files.len(), 5);
    let ids = Vocabulary::new(&catalog, &sources).unwrap();
    assert!(
        ids.names
            .keys()
            .map(String::as_str)
            .eq(["alias", "child", "leaf", "root"])
    );
}

#[test]
fn reports_missing_and_ambiguous_modules() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let dir = root.join("src/vscode");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("mod.rs"), "mod token;").unwrap();
    let module = syn::parse_quote!(crate::vscode);
    let error = || Sources::read(&root, &module).err().unwrap().to_string();
    let missing = error();
    assert!(missing.contains("missing module") && missing.contains("token.rs"));

    fs::create_dir(dir.join("token")).unwrap();
    fs::write(dir.join("token.rs"), "").unwrap();
    fs::write(dir.join("token/mod.rs"), "").unwrap();
    let ambiguous = error();
    assert!(ambiguous.contains("ambiguous module") && ambiguous.contains("token"));
}
