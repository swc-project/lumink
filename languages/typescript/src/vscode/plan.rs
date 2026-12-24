//! Adapt the shared scope assembler to native SWC spans.

use std::cmp::Reverse;

use super::{
    scope_ids::{Builder, Scopes as Sequence},
    scopes,
};
use crate::input::Profile;
use lumink_core::{ByteRange, InvalidOutput, VscodeSyntax};
use swc_next_ecma_ast::{Ast, Span};

pub(super) type Scopes = &'static ScopeSet;

pub(super) struct ScopeSet {
    pub(super) typescript: Sequence,
    pub(super) tsx: Sequence,
    pub(super) javascript: Sequence,
    pub(super) jsx: Sequence,
}

impl ScopeSet {
    fn select(&self, profile: Profile) -> Sequence {
        match profile {
            Profile::TypeScript => self.typescript,
            Profile::JavaScript => self.javascript,
            Profile::Tsx => self.tsx,
            Profile::Jsx => self.jsx,
        }
    }
}

type Layer = (ByteRange, Sequence);

pub(super) struct Plan {
    contexts: Vec<Layer>,
    suffixes: Vec<Layer>,
    next: usize,
    builder: Builder,
    profile: Profile,
}

impl Plan {
    pub(super) fn new(profile: Profile) -> Self {
        Self {
            contexts: Vec::new(),
            suffixes: Vec::new(),
            next: 0,
            builder: Builder::new(),
            profile,
        }
    }

    pub(super) fn add(&mut self, span: Span, scopes: Scopes) {
        if span.start < span.end {
            let range = (span.start..span.end).into();
            self.advance(range);
            self.contexts.push((range, scopes.select(self.profile)));
        }
    }

    // Computed access, JSX children and template delimiters follow a child
    // that SWC has yet to visit. The innermost pending suffix comes first.
    pub(super) fn after_prefix(&mut self, span: Span, scopes: Scopes) {
        if span.start < span.end {
            let range = (span.start..span.end).into();
            self.advance(range);
            self.suffixes.push((range, scopes.select(self.profile)));
        }
    }

    // Each template quasi is disjoint from the expressions still to be
    // visited. Push its escapes in stack order after scanning left to right.
    pub(super) fn quasi(&mut self, source: &str, span: Span) {
        let first = self.suffixes.len();
        for escape in super::lexical::escapes(source, span) {
            self.suffixes.push((
                (escape.start..escape.end).into(),
                scopes!("constant.character.escape.ts").select(self.profile),
            ));
        }
        self.suffixes[first..].reverse();
    }

    fn advance(&mut self, range: ByteRange) {
        while let Some(layer) = self
            .suffixes
            .pop_if(|(r, _)| (r.start, Reverse(r.end)) <= (range.start, Reverse(range.end)))
        {
            self.contexts.push(layer);
        }
    }

    pub(super) fn begin_tokens(&mut self) {
        self.contexts.extend(self.suffixes.drain(..).rev());
    }

    pub(super) fn comment(&mut self, source: &str, span: Span) {
        let text = &source[span.start as usize..span.end as usize];
        let block = text.starts_with("/*");
        let doc = text.starts_with("/**") && !text.starts_with("/**/");
        if !block {
            let start = source[..span.start as usize]
                .rfind(['\n', '\r'])
                .map_or(0, |index| index + 1);
            if start == span.start as usize
                && text.starts_with("///")
                && self.directive(source, span).is_some()
            {
                return;
            }
            if source[start..span.start as usize]
                .bytes()
                .all(|byte| matches!(byte, b' ' | b'\t'))
            {
                self.token(
                    Span::new(start as u32, span.start),
                    scopes!("punctuation.whitespace.comment.leading.ts"),
                );
            }
        }
        let scope = if doc {
            scopes!("comment.block.documentation.ts")
        } else if block {
            scopes!("comment.block.ts")
        } else {
            scopes!("comment.line.double-slash.ts")
        };
        let marker = scopes!("punctuation.definition.comment.ts");
        self.token(span, scope);
        self.token(
            Span::new(
                span.start,
                (span.start + if doc { 3 } else { 2 }).min(span.end),
            ),
            marker,
        );
        if doc {
            let body = &text[3..];
            self.docblock(body.strip_suffix("*/").unwrap_or(body), span.start + 3);
        }
        if block && text.ends_with("*/") {
            self.token(Span::new(span.end - 2, span.end), marker);
        }
    }

    pub(super) fn token(&mut self, span: Span, scopes: Scopes) {
        self.project(span, scopes.select(self.profile));
    }

    pub(super) fn embedded(&mut self, span: Span) {
        self.project(span, scopes!("source.embedded.ts").typescript);
    }

    #[inline]
    fn project(&mut self, span: Span, scopes: Sequence) {
        if scopes.is_empty() {
            return;
        }
        let range: ByteRange = (span.start..span.end).into();
        while let Some(&(context, names)) = self.contexts.get(self.next)
            && (context.start, Reverse(context.end)) <= (range.start, Reverse(range.end))
        {
            self.builder.push_layer(context, names);
            self.next += 1;
        }
        self.builder.push_layer(range, scopes);
    }

    pub(super) fn finish(mut self, ast: &Ast<'_>) -> Result<VscodeSyntax, InvalidOutput> {
        for &(range, scopes) in &self.contexts[self.next..] {
            self.builder.push_layer(range, scopes);
        }
        self.builder.finish(ast.source())
    }
}
