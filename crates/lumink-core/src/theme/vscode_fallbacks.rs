//! Standard VS Code semantic probes and language-owned extension overrides.

use crate::{ColorPatch, LanguageMetadata, SemanticFallback, StylePatch, SyntaxMode};

use super::{BoundFallback, modifier_bits, vscode::ScopeTheme};

// Only standard token kinds with a default TextMate scope belong here.
const STANDARD: &[SemanticFallback] = &[
    SemanticFallback::vscode("comment", &[], &["comment"]),
    SemanticFallback::vscode("string", &[], &["string"]),
    SemanticFallback::vscode("keyword", &[], &["keyword.control"]),
    SemanticFallback::vscode("number", &[], &["constant.numeric"]),
    SemanticFallback::vscode("regexp", &[], &["constant.regexp"]),
    SemanticFallback::vscode("operator", &[], &["keyword.operator"]),
    SemanticFallback::vscode("namespace", &[], &["entity.name.namespace"]),
    SemanticFallback::vscode("struct", &[], &["entity.name.type.struct"]),
    SemanticFallback::vscode("class", &[], &["entity.name.type.class", "support.class"]),
    SemanticFallback::vscode("enum", &[], &["entity.name.type.enum"]),
    SemanticFallback::vscode("interface", &[], &["entity.name.type.interface"]),
    SemanticFallback::vscode("typeParameter", &[], &["entity.name.type.parameter"]),
    SemanticFallback::vscode("type", &[], &["entity.name.type", "support.type"]),
    SemanticFallback::vscode("parameter", &[], &["variable.parameter"]),
    SemanticFallback::vscode(
        "variable",
        &[],
        &["variable.other.readwrite", "entity.name.variable"],
    ),
    SemanticFallback::vscode("property", &[], &["variable.other.property"]),
    SemanticFallback::vscode("enumMember", &[], &["variable.other.enummember"]),
    SemanticFallback::vscode("event", &[], &["variable.other.event"]),
    SemanticFallback::vscode("macro", &[], &["entity.name.function.preprocessor"]),
    SemanticFallback::vscode(
        "decorator",
        &[],
        &["entity.name.decorator", "entity.name.function"],
    ),
    SemanticFallback::vscode(
        "function",
        &[],
        &["entity.name.function", "support.function"],
    ),
    SemanticFallback::vscode(
        "method",
        &[],
        &["entity.name.function.member", "support.function"],
    ),
    SemanticFallback::vscode("variable", &["readonly"], &["variable.other.constant"]),
    SemanticFallback::vscode(
        "property",
        &["readonly"],
        &["variable.other.constant.property"],
    ),
    SemanticFallback::vscode("type", &["defaultLibrary"], &["support.type"]),
    SemanticFallback::vscode("class", &["defaultLibrary"], &["support.class"]),
    SemanticFallback::vscode("interface", &["defaultLibrary"], &["support.class"]),
    SemanticFallback::vscode(
        "variable",
        &["defaultLibrary"],
        &["support.variable", "support.other.variable"],
    ),
    SemanticFallback::vscode(
        "property",
        &["defaultLibrary"],
        &["support.variable.property"],
    ),
    SemanticFallback::vscode("function", &["defaultLibrary"], &["support.function"]),
    SemanticFallback::vscode(
        "variable",
        &["defaultLibrary", "readonly"],
        &["support.constant"],
    ),
    SemanticFallback::vscode(
        "property",
        &["defaultLibrary", "readonly"],
        &["support.constant.property"],
    ),
];

pub(super) fn bind(metadata: &LanguageMetadata, theme: &ScopeTheme) -> Vec<Vec<BoundFallback>> {
    let legend = &metadata.legend;
    let mut bound: Vec<Vec<BoundFallback>> =
        legend.token_types.iter().map(|_| Vec::new()).collect();
    let local = metadata
        .semantic_fallbacks
        .iter()
        .filter(|rule| rule.syntax == SyntaxMode::Vscode);
    let mut rules: Vec<_> = STANDARD
        .iter()
        .map(|r| (r, false))
        .chain(local.map(|r| (r, true)))
        .collect();
    // Language-specific rules break ties between equally specific matches.
    // Keep declaration order for any remaining ties.
    rules.sort_by_key(|(rule, local)| {
        ((usize::from(rule.kind.is_some()) + rule.modifiers.len()) * 100) + usize::from(*local) * 10
    });
    for (rule, _) in rules {
        let Some(modifiers) = modifier_bits(legend, rule.modifiers.iter().copied()) else {
            continue;
        };
        let scope = rule.styles.iter().find_map(|scope| {
            let mut style = theme.style(&[scope]);
            // VS Code's semantic scope lookup reads foreground and font only.
            style.background = ColorPatch::Inherit;
            (style != StylePatch::default()).then_some(style)
        });
        let style = scope.unwrap_or_default().overlay(rule.style);
        if style != StylePatch::default() {
            for (kind, bucket) in legend.token_types.iter().zip(&mut bound) {
                if rule.kind.is_none_or(|name| name == *kind) {
                    bucket.push(BoundFallback { modifiers, style });
                }
            }
        }
    }
    bound
}
