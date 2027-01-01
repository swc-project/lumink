use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
};

use serde_json::json;
use tree_sitter::{Language, Tree};

use super::{Grammar, Result, visit_trees};

#[derive(Default)]
struct Features {
    tokens: BTreeSet<String>,
    nodes: BTreeSet<String>,
    pairs: BTreeSet<String>,
    recovered: bool,
}

fn qualified(layer: &str, kind: &str) -> String {
    if layer.is_empty() {
        kind.into()
    } else {
        format!("{layer}:{kind}")
    }
}

fn vocabulary(language: &Language, layer: &str) -> impl Iterator<Item = String> {
    (0..language.node_kind_count() as u16)
        .filter(|&id| language.node_kind_is_visible(id) && language.node_kind_is_named(id))
        .filter_map(|id| language.node_kind_for_id(id))
        .map(|kind| qualified(layer, kind))
}

impl Features {
    fn record(&mut self, layer: &str, tree: &Tree) {
        self.recovered |= tree.root_node().has_error();
        let mut tokens = BTreeSet::new();
        let mut nodes = BTreeSet::new();
        let mut pairs = BTreeSet::new();
        let mut cursor = tree.walk();
        let mut ancestors = Vec::new();
        'walk: loop {
            let node = cursor.node();
            // Recovery placeholders are not evidence that a construct was present.
            let present = !node.is_missing() && !node.is_error() && !node.byte_range().is_empty();
            let named = (present && node.is_named()).then(|| node.kind());
            if let Some(kind) = named {
                nodes.insert(kind);
                if let Some(&Some(parent)) = ancestors.last() {
                    pairs.insert((parent, kind));
                }
            }
            if cursor.goto_first_child() {
                ancestors.push(named);
                continue;
            }
            if present {
                tokens.insert(node.kind());
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    break 'walk;
                }
                ancestors.pop();
            }
        }
        self.tokens
            .extend(tokens.into_iter().map(|t| qualified(layer, t)));
        self.nodes
            .extend(nodes.into_iter().map(|n| qualified(layer, n)));
        self.pairs.extend(
            pairs
                .into_iter()
                .map(|(p, c)| qualified(layer, &format!("{p} > {c}"))),
        );
    }
}

pub(super) fn report(
    grammar: &Grammar,
    children: &BTreeMap<&str, Grammar>,
    sources: &[PathBuf],
) -> Result<()> {
    let mut kinds: BTreeSet<_> = vocabulary(&grammar.language, "").collect();
    for (layer, injected) in children {
        kinds.extend(vocabulary(&injected.language, layer));
    }
    let mut files = Vec::new();
    for path in sources {
        let source = fs::read_to_string(path)?;
        let mut features = Features::default();
        visit_trees(grammar, children, &source, |layer, _, tree, _| {
            features.record(layer, tree);
            Ok(())
        })?;
        files.push(json!({
            "tokens": features.tokens, "nodes": features.nodes,
            "pairs": features.pairs, "recovered": features.recovered,
        }));
    }
    println!("{}", json!({ "kinds": kinds, "files": files }));
    Ok(())
}
