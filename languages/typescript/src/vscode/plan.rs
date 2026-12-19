//! Adapt the shared scope assembler to native SWC spans.

use std::cmp::Reverse;

use crate::input::{Profile, SourceMap};
use lumink_core::{ByteRange, InvalidOutput, VscodeSyntax, VscodeSyntaxBuilder};
use swc_next_ecma_ast::{Ast, Span};

pub(super) type Scopes = &'static ScopeSet;

pub(super) struct ScopeSet {
    pub(super) typescript: &'static [&'static str],
    pub(super) tsx: &'static [&'static str],
    pub(super) javascript: &'static [&'static str],
    pub(super) jsx: &'static [&'static str],
    pub(super) jsonc: &'static [&'static str],
}

impl ScopeSet {
    fn select(&self, profile: Profile) -> &'static [&'static str] {
        match profile {
            Profile::TypeScript | Profile::Json => self.typescript,
            Profile::JavaScript => self.javascript,
            Profile::Tsx => self.tsx,
            Profile::Jsx => self.jsx,
            Profile::Jsonc => self.jsonc,
        }
    }
}

type Layer = (ByteRange, &'static [&'static str]);

pub(super) struct Plan {
    contexts: Vec<Layer>,
    suffixes: Vec<Layer>,
    next_comment: usize,
    next: usize,
    builder: VscodeSyntaxBuilder,
    profile: Profile,
    map: SourceMap,
}

impl Plan {
    pub(super) fn new(profile: Profile, map: SourceMap) -> Self {
        Self {
            contexts: Vec::new(),
            suffixes: Vec::new(),
            next_comment: 0,
            next: 0,
            builder: VscodeSyntaxBuilder::new(),
            profile,
            map,
        }
    }

    pub(super) fn add(&mut self, span: Span, scopes: Scopes) {
        if let Some(range) = self.map.range(span)
            && !range.is_empty()
        {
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

    pub(super) fn comments_before(&mut self, ast: &Ast<'_>, offset: u32) {
        while let Some(comment) = ast.comments().get(self.next_comment)
            && comment.span.start <= offset
        {
            self.next_comment += 1;
            self.comment(ast.source(), comment.span);
        }
    }

    fn comment(&mut self, source: &str, span: Span) {
        let text = &source[span.start as usize..span.end as usize];
        let block = text.starts_with("/*");
        let doc = text.starts_with("/**") && !text.starts_with("/**/");
        let json = self.profile.is_json();
        if !json && !block {
            let start = source[..span.start as usize]
                .rfind(['\n', '\r'])
                .map_or(0, |index| index + 1);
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
        let scope = match (json, doc, block) {
            (true, true, _) => scopes!("comment.block.documentation.json"),
            (true, _, true) => scopes!("comment.block.json"),
            (true, _, _) => scopes!("comment.line.double-slash.js"),
            (false, true, _) => scopes!("comment.block.documentation.ts"),
            (false, _, true) => scopes!("comment.block.ts"),
            (false, _, _) => scopes!("comment.line.double-slash.ts"),
        };
        let marker = if json {
            scopes!("punctuation.definition.comment.json")
        } else {
            scopes!("punctuation.definition.comment.ts")
        };
        self.token(span, scope);
        self.token(
            Span::new(
                span.start,
                (span.start + if doc { 3 } else { 2 }).min(span.end),
            ),
            marker,
        );
        if block && text.ends_with("*/") {
            self.token(Span::new(span.end - 2, span.end), marker);
        }
    }

    pub(super) fn token(&mut self, span: Span, scopes: Scopes) {
        let scopes = scopes.select(self.profile);
        if scopes.is_empty() {
            return;
        }
        let Some(range) = self.map.range(span) else {
            return;
        };
        while let Some(&(context, names)) = self.contexts.get(self.next)
            && (context.start, Reverse(context.end)) <= (range.start, Reverse(range.end))
        {
            self.builder.push_layer(context, names);
            self.next += 1;
        }
        self.builder.push_layer(range, scopes);
    }

    pub(super) fn finish(mut self, ast: &Ast<'_>) -> Result<VscodeSyntax, InvalidOutput> {
        self.comments_before(ast, u32::MAX);
        for &(range, scopes) in &self.contexts[self.next..] {
            self.builder.push_layer(range, scopes);
        }
        self.builder.finish(self.map.source(ast.source()))
    }
}

const fn ends_with(name: &str, suffix: &str) -> bool {
    let name = name.as_bytes();
    let suffix = suffix.as_bytes();
    if suffix.len() > name.len() {
        return false;
    }
    let mut index = 0;
    while index < suffix.len() {
        if name[name.len() - suffix.len() + index] != suffix[index] {
            return false;
        }
        index += 1;
    }
    true
}

pub(super) const fn renamed_len(name: &str, old: &str, new: &str) -> usize {
    if ends_with(name, old) {
        name.len() - old.len() + new.len()
    } else {
        name.len()
    }
}

pub(super) const fn rename<const N: usize>(name: &str, old: &str, new: &str) -> [u8; N] {
    let replace = ends_with(name, old);
    let prefix = if replace {
        name.len() - old.len()
    } else {
        name.len()
    };
    let mut output = [0; N];
    let mut index = 0;
    while index < prefix {
        output[index] = name.as_bytes()[index];
        index += 1;
    }
    if replace {
        let mut next = 0;
        while next < new.len() {
            output[index] = new.as_bytes()[next];
            index += 1;
            next += 1;
        }
    }
    output
}
