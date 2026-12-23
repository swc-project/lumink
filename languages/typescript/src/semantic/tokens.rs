//! Match resolved occurrences to real parser tokens and encode the legend.

use lumink_core::{Legend, SemanticToken, TokenTypeId};
use swc_next_ecma_parser::{Token, TokenTag};

use super::facts::{
    Occurrence, OccurrenceContext, OccurrenceProvenance, OccurrenceRole, SymbolKind,
    SymbolModifiers,
};

vocabulary!(TokenKind, TOKEN_TYPES, {
    Namespace => "namespace",
    Class => "class",
    Enum => "enum",
    Interface => "interface",
    TypeParameter => "typeParameter",
    Type => "type",
    Parameter => "parameter",
    Variable => "variable",
    Property => "property",
    EnumMember => "enumMember",
    Function => "function",
    Method => "method",
});

vocabulary!(Modifier, MODIFIERS, {
    Declaration => "declaration",
    Readonly => "readonly",
    Static => "static",
    Async => "async",
    DefaultLibrary => "defaultLibrary",
    Local => "local",
});

pub(crate) const LEGEND: Legend = Legend {
    token_types: TOKEN_TYPES,
    token_modifiers: MODIFIERS,
};

pub(crate) struct OccurrenceCursor {
    facts: std::iter::Peekable<std::vec::IntoIter<Occurrence>>,
}

impl OccurrenceCursor {
    pub(crate) fn new(occurrences: Vec<Occurrence>) -> Self {
        Self {
            facts: occurrences.into_iter().peekable(),
        }
    }

    /// Return whether syntax should color this name as the builtin `undefined`.
    #[inline(always)]
    pub(crate) fn emit(&mut self, token: Token, output: &mut Vec<SemanticToken>) -> bool {
        let Some(fact) = self.take_for_token(token) else {
            return false;
        };
        if let Some(token) = semantic_token(fact) {
            output.push(token);
        }
        fact.provenance == OccurrenceProvenance::BuiltinUndefined
    }

    fn take_for_token(&mut self, token: Token) -> Option<Occurrence> {
        let tag = token.tag();
        if !tag.is_identifier_like()
            && !matches!(tag, TokenTag::PrivateIdentifier | TokenTag::JsxIdentifier)
        {
            return None;
        }
        let span = token.span();
        if span.start >= span.end {
            return None;
        }
        // Anchor each fact to a real token, including when the parser recovered.
        let key = (span.start, span.end);
        while self
            .facts
            .peek()
            .is_some_and(|fact| (fact.span.start, fact.span.end) < key)
        {
            self.facts.next();
        }
        self.facts
            .next_if(|fact| (fact.span.start, fact.span.end) == key)
    }
}

fn semantic_token(fact: Occurrence) -> Option<SemanticToken> {
    if matches!(
        fact.provenance,
        OccurrenceProvenance::Unresolved | OccurrenceProvenance::BuiltinUndefined
    ) {
        return None;
    }
    // A member-access position alone does not establish a member declaration.
    // Resolved members carry TypeShape evidence even when their kind is unchanged.
    if fact.provenance == OccurrenceProvenance::Syntax
        && fact.role == OccurrenceRole::Reference
        && fact.context == OccurrenceContext::Member
    {
        return None;
    }
    let kind = match fact.kind {
        SymbolKind::Namespace => TokenKind::Namespace,
        SymbolKind::Class => TokenKind::Class,
        SymbolKind::Enum => TokenKind::Enum,
        SymbolKind::Interface => TokenKind::Interface,
        SymbolKind::TypeParameter => TokenKind::TypeParameter,
        SymbolKind::TypeAlias => TokenKind::Type,
        SymbolKind::Parameter => TokenKind::Parameter,
        SymbolKind::Variable => TokenKind::Variable,
        SymbolKind::Property => TokenKind::Property,
        SymbolKind::EnumMember => TokenKind::EnumMember,
        SymbolKind::Function => TokenKind::Function,
        SymbolKind::Method => TokenKind::Method,
        SymbolKind::Unknown => return None,
    };
    let mut modifiers =
        u32::from(fact.role == OccurrenceRole::Declaration) << Modifier::Declaration as u32;
    for (flag, modifier) in [
        (SymbolModifiers::READONLY, Modifier::Readonly),
        (SymbolModifiers::STATIC, Modifier::Static),
        (SymbolModifiers::ASYNC, Modifier::Async),
        (SymbolModifiers::LOCAL, Modifier::Local),
        (SymbolModifiers::DEFAULT_LIBRARY, Modifier::DefaultLibrary),
    ] {
        if fact.modifiers.contains(flag) {
            modifiers |= 1 << modifier as u32;
        }
    }
    Some(SemanticToken {
        range: (fact.span.start..fact.span.end).into(),
        kind: TokenTypeId(kind as u32),
        modifiers,
    })
}
