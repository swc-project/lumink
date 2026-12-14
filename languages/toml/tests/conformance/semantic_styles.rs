use crate::diagnostic;

use lumink_core::{Mode, Style, compose, tokenize};
use lumink_language_toml::Toml;

fn byte_styles(source: &str, explicit: bool) -> Vec<Style> {
    let document = tokenize(&mut Toml, source, Mode::SemanticOnly).unwrap();
    assert!(document.captures().is_none());
    let theme = diagnostic::theme(explicit);
    let mut styles = vec![theme.base_style(); source.len()];
    for span in compose(&document, &theme).unwrap() {
        styles[span.range].fill(span.style);
    }
    styles
}

#[test]
fn semantic_only_retains_protocol_roles_and_only_uses_available_semantic_styles() {
    let source = include_str!("../inputs/representative.toml");
    for explicit in [false, true] {
        let styles = byte_styles(source, explicit);
        for (marker, text, default, selected) in [
            ("true = false", "true", "base", "property"),
            ("true = false", "false", "base", "boolean"),
            (r#"escape: \""#, r#"\""#, "string", "string"),
            (r#""escape\u0064-key""#, r#"\u0064"#, "base", "property"),
            ("[database.", "database", "base", "namespace"),
            ("[database.", "[", "operator", "operator"),
            (
                "date = 1979-05-27",
                "1979-05-27",
                "base",
                "constant.builtin",
            ),
            ("# region servers", "region", "keyword", "keyword"),
            ("integers = [0", "[", "base", "base"),
        ] {
            let start = source.find(marker).unwrap() + marker.find(text).unwrap();
            let range = start..start + text.len();
            let role = if explicit { selected } else { default };
            assert!(
                styles[range.clone()]
                    .iter()
                    .all(|style| *style == diagnostic::palette::style(role)),
                "{range:?} {text:?}: expected {role}, explicit semantic rules={explicit}"
            );
        }
    }
}

#[test]
fn semantic_only_multiline_semantics_cover_lf_crlf_and_invalid_lone_cr() {
    let source = include_str!("../inputs/legacy-line-endings.toml");
    for explicit in [false, true] {
        let styles = byte_styles(source, explicit);
        assert!(
            styles[8..38]
                .iter()
                .all(|style| *style == diagnostic::palette::style("string"))
        );
    }
}
