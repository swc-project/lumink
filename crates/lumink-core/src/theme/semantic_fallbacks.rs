//! Resolve shared semantic roles once per legend, before applying language defaults.

use crate::{Legend, StylePatch};

use super::{BoundFallback, modifier_bits};

pub(super) fn bind(
    legend: &Legend,
    mut exact: impl FnMut(&str) -> Option<StylePatch>,
) -> Vec<Vec<BoundFallback>> {
    let mut type_key = String::new();
    let bind_kind = |kind: &str| {
        let mut layers = Vec::new();
        let mut add = |modifier: Option<&str>, keys: &[&str]| {
            let Some(modifiers) = modifier_bits(legend, modifier.into_iter()) else {
                return;
            };
            if let Some(style) = keys.iter().copied().find_map(&mut exact) {
                layers.push(BoundFallback { modifiers, style });
            }
        };

        // A modifier only replaces the fields it supplies. Bind the base first.
        match kind {
            "keyword" | "number" | "operator" | "string" | "label" | "property" | "variable"
            | "type" => add(None, &[kind]),
            "class" | "enum" | "interface" | "struct" => {
                type_key.clear();
                type_key.push_str("type.");
                type_key.push_str(kind);
                add(None, &[&type_key, kind, "type"]);
                type_key.push_str(".definition");
                add(Some("declaration"), &[&type_key, "type.definition"]);
            }
            "typeParameter" => {
                add(None, &["type.parameter", "type"]);
                add(
                    Some("declaration"),
                    &["type.parameter.definition", "type.definition"],
                );
            }
            "parameter" => add(None, &["variable.parameter"]),
            "enumMember" => add(None, &["type.enum.member", "type.enum", "variant"]),
            "namespace" => add(None, &[kind, "module", "type"]),
            "function" | "method" => {
                if kind == "method" {
                    add(None, &["function.method", "function"]);
                } else {
                    add(None, &[kind]);
                }
                add(Some("defaultLibrary"), &["function.builtin"]);
            }
            "macro" => add(None, &["function.macro", "function"]),
            "decorator" => add(
                None,
                &["function.decorator", "function.annotation", "attribute"],
            ),
            "comment" => {
                add(None, &[kind]);
                add(
                    Some("documentation"),
                    &["comment.documentation", "comment.doc"],
                );
            }
            _ => {}
        }
        layers
    };
    legend.token_types.iter().copied().map(bind_kind).collect()
}
