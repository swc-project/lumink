use std::{collections::BTreeMap, fs, path::Path};

use lumink_core::{ColorPatch, Highlighter, Mode, SyntaxMode, Theme};
use lumink_language_typescript::TypeScript;
use lumink_theme_compiler::ThemeSource;
use serde_json::{Map, Value, json};

const VSCODE: &str = include_str!("inputs/themes/vscode-semantic.json");
const PROJECTIONS: &str = include_str!("inputs/themes/semantic-projections.json");
const FLAGS: [&str; 4] = ["bold", "italic", "underline", "strikethrough"];

// GitHub.github-vscode-theme 6.3.5, themes/dark.json (see the github-dark
// entry in vscode-semantic.json). Original SHA-256:
// ae3c9cc457fed8fc6a09b1f900981be01076cff606988d7b8a2c0c1f04183a3f
// Expand scope lists in order, overlay the repeated regexp escape selector
// and omit the unsupported carriage-return display text. See the Primer
// license in crates/lumink-themes/src/github/github.license.
const GITHUB_DARK_VSCODE: &[u8] = include_bytes!("inputs/themes/github-dark-vscode.json");

#[test]
fn github_dark_fixture_uses_native_vscode_scopes() {
    let bytes = ThemeSource::from_json(GITHUB_DARK_VSCODE)
        .unwrap()
        .compile()
        .unwrap();
    let theme = Theme::from_bytes(&bytes).unwrap();
    assert_eq!(theme.syntax_mode(), SyntaxMode::Vscode);
    let rules = theme.vscode_syntax.as_ref().unwrap();
    assert_eq!(rules.len(), 73);
    let escape = rules
        .iter()
        .find(|(selector, _)| selector.as_str() == "string.regexp constant.character.escape")
        .unwrap();
    assert_eq!(escape.1.bold, Some(true));

    let source = "const text = \"ok\"; // note";
    let doc = Highlighter::new(TypeScript::default(), &theme)
        .unwrap()
        .highlight_document(source)
        .unwrap();
    assert_eq!(doc.tokens().mode(), Mode::SyntaxOnly);
    assert!(doc.tokens().vscode_syntax().is_some());
    let styled = doc.styled();
    assert_eq!(styled.foreground(), Some([225, 228, 232, 255]));
    assert_eq!(styled.background(), Some([36, 41, 46, 255]));
    for (word, rgb) in [
        ("const", [249, 117, 131, 255]),
        ("ok", [158, 203, 255, 255]),
        ("note", [106, 115, 125, 255]),
    ] {
        let offset = source.find(word).unwrap();
        let span = styled
            .spans()
            .iter()
            .find(|span| span.range.contains(&offset))
            .unwrap();
        assert_eq!(span.style.foreground, Some(rgb), "{word}");
    }
}

fn sources() -> BTreeMap<String, ThemeSource> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../crates/lumink-themes/src");
    let mut sources = BTreeMap::new();
    for family in fs::read_dir(root).unwrap() {
        let path = family.unwrap().path();
        if !path.is_dir() {
            continue;
        }
        for entry in fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|ext| ext == "json") {
                let id = path.file_stem().unwrap().to_str().unwrap().to_owned();
                let source = ThemeSource::from_json(&fs::read(&path).unwrap()).unwrap();
                assert_eq!(source.syntax_mode, SyntaxMode::Zed, "{id}");
                assert!(!source.styles.is_empty(), "{id}");
                assert!(sources.insert(id, source).is_none());
            }
        }
    }
    sources
}

fn semantic_reference(semantic: Map<String, Value>) -> ThemeSource {
    let json = json!({
        "name": "Upstream reference", "document": {},
        "syntax": {}, "semantic": semantic,
    });
    ThemeSource::from_json(&serde_json::to_vec(&json).unwrap()).unwrap()
}

fn semantic_style(value: &Value) -> Value {
    if value.is_string() {
        return value.clone();
    }
    let mut result = value.as_object().unwrap().clone();
    if let Some(font_style) = result.remove("fontStyle") {
        let words: Vec<_> = font_style.as_str().unwrap().split_whitespace().collect();
        for flag in FLAGS {
            result.insert(flag.into(), words.contains(&flag).into());
        }
    }
    Value::Object(result)
}

#[test]
fn github_classic_has_readable_keyword_colors() {
    let sources = sources();
    for (id, color) in [
        ("github-dark", [0xf9, 0x75, 0x83, 0xff]),
        ("github-light", [0xd7, 0x3a, 0x49, 0xff]),
    ] {
        for key in ["keyword", "keyword.type"] {
            assert_eq!(
                sources[id].styles[key].foreground,
                ColorPatch::Set(color),
                "{id} {key}"
            );
        }
    }
}

#[test]
fn semantic_matches_vscode_values_and_rule_order() {
    let upstream: BTreeMap<String, Value> = serde_json::from_str(VSCODE).unwrap();
    let projections: BTreeMap<String, Value> = serde_json::from_str(PROJECTIONS).unwrap();
    let sources = sources();
    assert!(sources.keys().eq(upstream.keys()));
    for (id, source) in sources {
        assert!(
            upstream[&id]["rules"].is_null() || upstream[&id]["source"]["url"].is_string(),
            "{id}: expected a pinned source for the rules"
        );
        if projections.contains_key(&id) {
            assert!(
                upstream[&id]["rules"].is_null(),
                "{id}: direct rules take precedence"
            );
            continue;
        }
        let semantic = if upstream[&id]["rules"].is_null() {
            // A reviewed null reference must not acquire invented semantic rules.
            Map::new()
        } else {
            upstream[&id]["rules"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(key, style)| (key.clone(), semantic_style(style)))
                .collect()
        };
        let expected = semantic_reference(semantic);
        assert_eq!(source.semantic_rules, expected.semantic_rules, "{id}");
    }
}

#[test]
fn derived_semantics_preserve_vscode_selectors_and_named_palette_roles() {
    let upstream: BTreeMap<String, Value> = serde_json::from_str(VSCODE).unwrap();
    let projections: BTreeMap<String, Value> = serde_json::from_str(PROJECTIONS).unwrap();
    let sources = sources();
    for (id, projection) in projections {
        assert!(
            upstream[&id]["rules"].is_null(),
            "{id}: direct rules take precedence"
        );
        let colors: BTreeMap<_, _> = projection["palette"]["roles"]
            .as_object()
            .unwrap()
            .values()
            .map(|role| (role["from"].as_str().unwrap(), role["to"].as_str().unwrap()))
            .collect();
        let base = projection["from"].as_str().unwrap();
        let semantic = upstream[base]["rules"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(selector, style)| {
                let mut style = style.clone();
                match &mut style {
                    Value::String(color) => *color = colors[color.as_str()].to_owned(),
                    Value::Object(fields) => {
                        for field in ["foreground", "background"] {
                            if let Some(Value::String(color)) = fields.get_mut(field) {
                                *color = colors[color.as_str()].to_owned();
                            }
                        }
                    }
                    _ => panic!("{id}: invalid semantic style"),
                }
                (selector.clone(), semantic_style(&style))
            })
            .collect();
        let expected = semantic_reference(semantic);
        assert_eq!(sources[&id].semantic_rules, expected.semantic_rules, "{id}");
    }
}
