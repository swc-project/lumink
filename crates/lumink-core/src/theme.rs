//! Bind named syntax styles and semantic selectors to a language's numeric IDs.

use crate::{
    LanguageMetadata, Legend, SemanticToken, Style, StylePatch, SyntaxMode, TokenTypeId,
    VscodeSelector, compose::CaptureStyles,
};

mod semantic_fallbacks;
mod vscode;
mod vscode_fallbacks;

/// A reusable binding for exactly one language metadata table.
pub struct PreparedTheme<'a> {
    metadata: &'a LanguageMetadata,
    pub(crate) base_style: Style,
    pub(crate) captures: CaptureStyles,
    vscode: Option<vscode::ScopeTheme>,
    fallbacks: Vec<Vec<BoundFallback>>,
    language_fallbacks: Vec<BoundRule>,
    rules: Vec<BoundRule>,
}

struct BoundFallback {
    modifiers: u32,
    style: StylePatch,
}

struct BoundRule {
    kind: Option<TokenTypeId>,
    modifiers: u32,
    specificity: usize,
    style: StylePatch,
}

#[derive(Debug)]
pub struct MetadataMismatch;

impl std::fmt::Display for MetadataMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("theme and document use different language metadata or syntax modes")
    }
}

impl std::error::Error for MetadataMismatch {}

impl<'a> PreparedTheme<'a> {
    /// Compose once, retaining the source and document style for both renderers.
    pub fn compose_document<'source>(
        &self,
        document: &crate::TokenizedDocument<'source>,
    ) -> Result<crate::StyledDocument<'source>, MetadataMismatch> {
        Ok(crate::StyledDocument {
            source: document.source(),
            base: self.base_style,
            spans: self.compose(document)?,
        })
    }

    pub fn compose(
        &self,
        document: &crate::TokenizedDocument<'_>,
    ) -> Result<Vec<crate::StyledSpan>, MetadataMismatch> {
        if !std::ptr::eq(self.metadata, document.metadata())
            || document
                .syntax_mode()
                .is_some_and(|mode| mode != self.syntax_mode())
        {
            return Err(MetadataMismatch);
        }
        Ok(crate::compose::compose_prepared(document, self))
    }

    pub(crate) fn new(
        metadata: &'a LanguageMetadata,
        base_style: Style,
        lookup: impl Fn(&str) -> Option<StylePatch>,
    ) -> Self {
        // Reuse one buffer for qualified lookups throughout binding. The composer
        // only sees resolved patches indexed by the language's numeric IDs.
        let mut qualified = String::new();
        let mut syntax = |name: &str| {
            let shared = lookup(name);
            qualified.clear();
            qualified.push_str(name);
            qualified.push(':');
            qualified.push_str(metadata.language);
            match lookup(&qualified) {
                Some(local) => Some(shared.unwrap_or_default().overlay(local)),
                None => shared,
            }
        };
        let captures = metadata
            .capture_names
            .iter()
            .copied()
            .map(|mut name| {
                loop {
                    if let Some(style) = syntax(name) {
                        // An explicit empty capture stops the dotted-name search.
                        return (style != StylePatch::default()).then_some(style);
                    }
                    name = name.rsplit_once('.')?.0;
                }
            })
            .collect();
        let legend = &metadata.legend;
        let mut exact = |name: &str| syntax(name).filter(|style| *style != StylePatch::default());
        let fallbacks = legend
            .token_types
            .iter()
            .map(|name| {
                semantic_fallbacks::rules(name)
                    .iter()
                    .filter_map(|rule| {
                        let modifiers = modifier_bits(legend, rule.modifiers.iter().copied())?;
                        let style = rule.styles.iter().copied().find_map(&mut exact)?;
                        Some(BoundFallback { modifiers, style })
                    })
                    .collect()
            })
            .collect();
        let mut language_fallbacks: Vec<_> = metadata
            .semantic_fallbacks
            .iter()
            .filter(|rule| rule.syntax == SyntaxMode::Zed)
            .filter_map(|rule| {
                let named = rule
                    .styles
                    .iter()
                    .copied()
                    .find_map(&mut exact)
                    .unwrap_or_default();
                let style = named.overlay(rule.style);
                if style == StylePatch::default() {
                    return None;
                }
                bind_rule(
                    metadata,
                    rule.kind,
                    rule.modifiers.iter().copied(),
                    None,
                    style,
                )
            })
            .collect();
        language_fallbacks.sort_by_key(|rule| rule.specificity);
        Self {
            metadata,
            base_style,
            captures: CaptureStyles::new(base_style, captures),
            vscode: None,
            fallbacks,
            language_fallbacks,
            rules: Vec::new(),
        }
    }

    pub(crate) fn new_vscode(
        metadata: &'a LanguageMetadata,
        base_style: Style,
        entries: &[(VscodeSelector<'_>, StylePatch)],
    ) -> Self {
        let scopes = vscode::ScopeTheme::new(entries);
        let fallbacks = vscode_fallbacks::bind(metadata, &scopes);
        Self {
            metadata,
            base_style,
            captures: CaptureStyles::new(base_style, Vec::new()),
            vscode: Some(scopes),
            fallbacks,
            language_fallbacks: Vec::new(),
            rules: Vec::new(),
        }
    }

    /// The syntax representation requested by this theme.
    pub fn syntax_mode(&self) -> SyntaxMode {
        if self.vscode.is_some() {
            SyntaxMode::Vscode
        } else {
            SyntaxMode::Zed
        }
    }

    pub(crate) fn vscode_step<'s>(
        &self,
        inherited: StylePatch,
        name: &str,
        ancestors: impl Iterator<Item = &'s str> + Clone,
    ) -> StylePatch {
        self.vscode
            .as_ref()
            .map_or(inherited, |theme| theme.step(inherited, name, ancestors))
    }

    pub(crate) fn add_rule<'s>(
        &mut self,
        kind: Option<&str>,
        modifiers: impl Iterator<Item = &'s str>,
        language: Option<&str>,
        style: StylePatch,
    ) {
        if let Some(rule) = bind_rule(self.metadata, kind, modifiers, language, style) {
            self.rules.push(rule);
        }
    }

    pub(crate) fn finish(mut self) -> Self {
        self.rules.sort_by_key(|rule| rule.specificity);
        self
    }

    pub(crate) fn semantic_style(&self, token: &SemanticToken) -> StylePatch {
        let fallback = self.fallbacks[token.kind.0 as usize]
            .iter()
            .filter(|rule| token.modifiers & rule.modifiers == rule.modifiers)
            .fold(StylePatch::default(), |style, rule| {
                style.overlay(rule.style)
            });
        self.language_fallbacks
            .iter()
            .chain(&self.rules)
            .filter(|rule| {
                rule.kind.is_none_or(|kind| kind == token.kind)
                    && token.modifiers & rule.modifiers == rule.modifiers
            })
            .fold(fallback, |style, rule| style.overlay(rule.style))
    }
}

fn bind_rule<'s>(
    metadata: &LanguageMetadata,
    kind: Option<&str>,
    modifiers: impl Iterator<Item = &'s str>,
    language: Option<&str>,
    style: StylePatch,
) -> Option<BoundRule> {
    if language.is_some_and(|id| id != metadata.language) {
        return None;
    }
    let legend = &metadata.legend;
    let kind = match kind {
        Some(name) => {
            let index = legend.token_types.iter().position(|&entry| entry == name)?;
            Some(TokenTypeId(index as u32))
        }
        None => None,
    };
    let modifiers = modifier_bits(legend, modifiers)?;
    let specificity = 100 * (usize::from(kind.is_some()) + modifiers.count_ones() as usize)
        + 10 * usize::from(language.is_some());
    Some(BoundRule {
        kind,
        modifiers,
        specificity,
        style,
    })
}

fn modifier_bits<'a>(legend: &Legend, mut modifiers: impl Iterator<Item = &'a str>) -> Option<u32> {
    modifiers.try_fold(0_u32, |bits, name| {
        let index = legend
            .token_modifiers
            .iter()
            .position(|&entry| entry == name)?;
        Some(bits | 1_u32.checked_shl(index.try_into().ok()?)?)
    })
}
