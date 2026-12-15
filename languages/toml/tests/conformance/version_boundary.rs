use lumink_core::{Language, Mode, TokenStreams};
use lumink_language_toml::Toml;
use serde_json::Value;

#[test]
fn server_snapshots_cover_default_and_explicit_versions() {
    let default: Value = serde_json::from_str(include_str!(
        "../snapshots/tombi/boundaries/default-version.toml.json"
    ))
    .unwrap();
    assert_eq!(default["tomlVersion"], "v1.0.0");
    assert_eq!(default["versionSource"], "default");

    let explicit: Value = serde_json::from_str(include_str!(
        "../snapshots/tombi/boundaries/toml-1.1.toml.json"
    ))
    .unwrap();
    assert_eq!(explicit["tomlVersion"], "v1.1.0");
    assert_eq!(explicit["versionSource"], "comment");
}

#[test]
fn toml_1_1_escapes_apply_only_to_basic_strings() {
    let source = r#"s = ["\e\x1B", '\e\x1B', """\x41""", "\x0!"]"#;
    let TokenStreams::Zed { captures, .. } = Toml.collect_tokens(source, Mode::SyntaxOnly).unwrap()
    else {
        unreachable!()
    };
    let escapes: Vec<_> = captures
        .iter()
        .filter(|capture| Toml.metadata().capture_names[capture.kind.0 as usize] == "string.escape")
        .map(|capture| &source[capture.range.start as usize..capture.range.end as usize])
        .collect();
    assert_eq!(escapes, [r"\e", r"\x1B", r"\x41"]);

    let TokenStreams::Vscode { syntax, .. } = Toml
        .collect_vscode_tokens(source, Mode::SyntaxOnly)
        .unwrap()
        .unwrap()
    else {
        unreachable!()
    };
    let valid: Vec<_> = syntax
        .runs()
        .filter(|(_, scopes)| scopes.leaf() == Some("constant.character.escape.toml"))
        .map(|(range, _)| &source[range.start as usize..range.end as usize])
        .collect();
    assert_eq!(valid, escapes);
    assert!(
        syntax
            .runs()
            .any(|(_, scopes)| scopes.leaf() == Some("invalid.illegal.escape.toml"))
    );
}
