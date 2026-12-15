use std::collections::HashSet;

use lumink_core::{Language, Mode, TokenStreams};
use lumink_language_toml::Toml;
use serde_json::Value;

fn semantics(source: &str) -> Vec<lumink_core::SemanticToken> {
    let TokenStreams::SemanticOnly { semantic } =
        Toml.collect_tokens(source, Mode::SemanticOnly).unwrap()
    else {
        unreachable!()
    };
    semantic
}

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
fn every_version_boundary_compares_the_full_reference_stream() {
    use lumink_test_support::{fixtures, lsp};
    for input in fixtures::inputs(env!("CARGO_MANIFEST_DIR"), "boundaries", &["toml"]) {
        let record = serde_json::from_str(&input.read("tombi", "json")).unwrap();
        let server = lsp::decode(
            &input.source,
            &record,
            Toml.metadata(),
            lsp::Lengths::Multiline,
        )
        .tokens;
        let native = semantics(&input.source);
        // Snapshot every unresolved difference while preserving the complete
        // direct server stream and each differing token.
        let identity = |token: &lumink_core::SemanticToken| {
            (
                token.range.start,
                token.range.end,
                token.kind.0,
                token.modifiers,
            )
        };
        let server_ids: HashSet<_> = server.iter().map(identity).collect();
        let native_ids: HashSet<_> = native.iter().map(identity).collect();
        let differences = server
            .iter()
            .filter(|token| !native_ids.contains(&identity(token)))
            .map(|token| ("server-only", token))
            .chain(
                native
                    .iter()
                    .filter(|token| !server_ids.contains(&identity(token)))
                    .map(|token| ("native-only", token)),
            )
            .map(|(label, token)| {
                format!(
                    "{label}\t{}\t{}\t{}\t{}",
                    token.range.start,
                    token.range.end,
                    Toml.metadata().legend.token_types[token.kind.0 as usize],
                    token.modifiers
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        let report = if differences.is_empty() {
            differences
        } else {
            format!("{differences}\n")
        };
        fixtures::assert_report(
            env!("CARGO_MANIFEST_DIR"),
            &format!("{}.tombi.tsv", input.name),
            &report,
        );
    }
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
