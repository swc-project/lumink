//! Dispatch Lua and annotation facts to the requested projections.

use lumink_core::{Mode, SemanticToken, SyntaxMode, TokenStreams};
use lumink_parser_lua::{
    Event, EventKind as E, ParseOptions, Role, Sink, Span, TokenKind as K, doc, parse_with_options,
    reduction::{Reduction, ReductionKind},
    span_text,
};

use crate::{Lua, LuaError, semantic, syntax, vscode};

pub(super) fn collect(
    source: &str,
    lua: Lua,
    mode: Mode,
    syntax: SyntaxMode,
) -> Result<TokenStreams, LuaError> {
    u32::try_from(source.len()).map_err(|_| LuaError::SourceTooLarge)?;
    let zed = || syntax::Collector::new(source);
    let vscode = || vscode::Events::new(source, lua.annotations);
    let semantics = || semantic::Events::new(source, lua.version);
    match (mode, syntax) {
        (Mode::SyntaxOnly, SyntaxMode::Zed) => Highlight::new(source, lua, zed(), ()).collect(),
        (Mode::SyntaxOnly, SyntaxMode::Vscode) => {
            Highlight::new(source, lua, vscode(), ()).collect()
        }
        (Mode::Combined, SyntaxMode::Zed) => {
            Highlight::new(source, lua, zed(), semantics()).collect()
        }
        (Mode::Combined, SyntaxMode::Vscode) => {
            Highlight::new(source, lua, vscode(), semantics()).collect()
        }
        (Mode::SemanticOnly, _) => Highlight::new(source, lua, (), semantics()).collect(),
    }
}

// Choose a vocabulary once per file. The parser can then emit each ordinary
// token straight to its collector, regardless of the annotation setting.
trait Projection {
    const TEXTMATE: bool = false;

    fn token(&mut self, kind: K, role: Role, span: Span);
    fn region(&mut self, _event: Event) {}
    fn comment(&mut self, span: Span);
    fn annotation(&mut self, event: doc::Event, long: bool, last: &mut Span);
    fn finish(self, semantic: Vec<SemanticToken>) -> Result<TokenStreams, LuaError>;
}

impl Projection for syntax::Collector<'_> {
    #[inline(always)]
    fn token(&mut self, kind: K, role: Role, span: Span) {
        self.token(kind, role, span);
    }

    fn comment(&mut self, span: Span) {
        self.comment(span);
    }

    fn annotation(&mut self, event: doc::Event, long: bool, _: &mut Span) {
        if !long || matches!(event.kind, doc::EventKind::LongComment { .. }) {
            self.annotation(event);
        }
    }

    fn finish(self, semantic: Vec<SemanticToken>) -> Result<TokenStreams, LuaError> {
        Ok(TokenStreams::Zed {
            captures: self.finish(),
            semantic,
        })
    }
}

impl Projection for vscode::Events<'_> {
    const TEXTMATE: bool = true;

    #[inline(always)]
    fn token(&mut self, kind: K, role: Role, span: Span) {
        self.token(kind, role, span);
    }

    fn region(&mut self, event: Event) {
        self.event(event);
    }

    fn comment(&mut self, span: Span) {
        self.comment(span);
    }

    fn annotation(&mut self, event: doc::Event, _: bool, last: &mut Span) {
        use doc::EventKind as D;
        match event.kind {
            D::Comment { .. } if event.span.start == last.start => *last = event.span,
            D::TrailingSpace => last.end = event.span.start,
            _ => {}
        }
    }

    fn finish(self, semantic: Vec<SemanticToken>) -> Result<TokenStreams, LuaError> {
        Ok(TokenStreams::Vscode {
            syntax: self.finish().map_err(LuaError::Syntax)?,
            semantic,
        })
    }
}

impl Projection for () {
    fn token(&mut self, _: K, _: Role, _: Span) {}
    fn comment(&mut self, _: Span) {}
    fn annotation(&mut self, _: doc::Event, _: bool, _: &mut Span) {}

    fn finish(self, semantic: Vec<SemanticToken>) -> Result<TokenStreams, LuaError> {
        Ok(TokenStreams::SemanticOnly { semantic })
    }
}

// Syntax requests carry no space for scopes, bindings or expression stacks.
trait Semantics<'a> {
    const ENABLED: bool;
    fn events(&mut self) -> Option<&mut semantic::Events<'a>>;
    fn tokens(self) -> Vec<SemanticToken>;
}

impl<'a> Semantics<'a> for () {
    const ENABLED: bool = false;
    fn events(&mut self) -> Option<&mut semantic::Events<'a>> {
        None
    }

    fn tokens(self) -> Vec<SemanticToken> {
        Vec::new()
    }
}

impl<'a> Semantics<'a> for semantic::Events<'a> {
    const ENABLED: bool = true;
    fn events(&mut self) -> Option<&mut semantic::Events<'a>> {
        Some(self)
    }

    fn tokens(self) -> Vec<SemanticToken> {
        self.finish()
    }
}

// A group borrows a single source interval. TextMate can emit all but the
// last comment immediately. Its trailing spaces may depend on earlier tags.
#[derive(Clone, Copy)]
struct Group {
    start: u32,
    last: Span,
    long: bool,
}

impl Group {
    fn new(span: Span, long: bool) -> Self {
        Self {
            start: span.start,
            last: span,
            long,
        }
    }
}

struct Highlight<'a, P, S> {
    lua: Lua,
    source: &'a str,
    syntax: P,
    semantic: S,
    comments: Option<Group>,
    annotations: doc::Buffer,
    inline_owner: Option<u32>,
}

impl<'a, P: Projection, S: Semantics<'a>> Highlight<'a, P, S> {
    fn new(source: &'a str, lua: Lua, syntax: P, semantic: S) -> Self {
        Self {
            lua,
            source,
            syntax,
            semantic,
            comments: None,
            annotations: doc::Buffer::default(),
            inline_owner: None,
        }
    }

    fn collect(mut self) -> Result<TokenStreams, LuaError> {
        let options = ParseOptions {
            version: self.lua.version,
            reductions: S::ENABLED,
        };
        parse_with_options(self.source, options, &mut self)
            .map_err(|_| LuaError::SourceTooLarge)?;
        self.flush_comments(None);
        self.syntax.finish(self.semantic.tokens())
    }

    fn push_comment(&mut self, kind: K, span: Span, previous_end: u32) {
        if !self.lua.annotations {
            return self.plain_comment(kind, span);
        }
        let long = kind == K::LongComment;
        if let Some(group) = self.comments {
            if self.inline_owner.is_none() && adjacent(self.source, group.last.end, span.start) {
                return self.extend_group(group, span, long);
            }
            self.flush_comments(None);
        }
        if !starts_group(self.source, span, long) {
            return self.plain_comment(kind, span);
        }
        self.comments = Some(Group::new(span, long));
        let gap = &self.source[previous_end as usize..span.start as usize];
        self.inline_owner =
            (previous_end > 0 && !gap.contains(['\r', '\n'])).then_some(previous_end);
    }

    fn extend_group(&mut self, group: Group, span: Span, long: bool) {
        // Long comments have their own delimiter and may span multiple lines.
        // Close the physical group without losing its semantic owner.
        if long || group.long {
            self.parse_comments(group);
            self.comments = Some(Group::new(span, long));
            return;
        }
        if P::TEXTMATE {
            self.syntax.comment(group.last);
        }
        self.comments = Some(Group {
            last: span,
            ..group
        });
    }

    fn plain_comment(&mut self, kind: K, span: Span) {
        self.syntax.comment(span);
        if let Some(semantic) = self.semantic.events() {
            semantic.comment(span, kind == K::LongComment);
        }
    }

    fn flush_comments(&mut self, next: Option<u32>) {
        let Some(group) = self.comments.take() else {
            return;
        };
        self.parse_comments(group);
        let inline = self.inline_owner.take();
        if let Some(semantic) = self.semantic.events() {
            let owner =
                inline.or_else(|| next.filter(|&pos| adjacent(self.source, group.last.end, pos)));
            semantic.end_annotations(owner, inline.is_some());
        }
    }

    fn parse_comments(&mut self, group: Group) {
        let Group {
            start,
            mut last,
            long,
        } = group;
        // Long comments have one opaque syntax capture in both vocabularies.
        // TextMate needs the full group only for an ambiguous trailing boundary.
        if !S::ENABLED
            && (long || (P::TEXTMATE && !span_text(self.source, last).ends_with([' ', '\t'])))
        {
            return self.syntax.comment(last);
        }
        let text = span_text(self.source, start..last.end);
        let options = doc::ParseOptions {
            offset: start,
            reductions: S::ENABLED,
        };
        let events = self
            .annotations
            .parse(text, options)
            .expect("comment lies inside the checked file");
        for &event in events {
            self.syntax.annotation(event, long, &mut last);
            if let Some(semantic) = self.semantic.events() {
                semantic.annotation(event);
            }
        }
        if P::TEXTMATE {
            self.syntax.comment(last);
        }
    }
}

impl<'a, P: Projection, S: Semantics<'a>> Sink for Highlight<'a, P, S> {
    fn comment(&mut self, kind: K, span: Span, previous_end: u32, last: bool) {
        self.push_comment(kind, span, previous_end);
        // Syntax needs no owner. Inline assertions must reach the expression
        // stack before its next reduction consumes the annotated operand.
        if self.comments.is_some()
            && ((!S::ENABLED && last) || (kind == K::LongComment && self.inline_owner.is_some()))
        {
            self.flush_comments(None);
        }
    }

    #[inline(always)]
    fn event(&mut self, event: Event) {
        if S::ENABLED
            && self.comments.is_some()
            && matches!(event.kind, E::Token(..) | E::RegionStart(_))
        {
            self.flush_comments(Some(event.span.start));
        }
        match event.kind {
            E::Token(kind, role) => {
                self.syntax.token(kind, role, event.span);
                if let Some(semantic) = self.semantic.events() {
                    semantic.token(kind, role, event.span, event.recovered);
                }
            }
            E::RegionStart(_) | E::RegionEnd(_) | E::Parameters => self.syntax.region(event),
            E::Error(_) => {}
        }
    }

    fn reduction(&mut self, reduction: Reduction) {
        // An unconsumed cast at the end of a block belongs to that block.
        if self.comments.is_some()
            && (matches!(reduction.kind, ReductionKind::ScopeEnd)
                || (matches!(
                    reduction.kind,
                    ReductionKind::Local { .. } | ReductionKind::Global { .. }
                ) && self.inline_owner.is_some()))
        {
            self.flush_comments(None);
        }
        if let Some(semantic) = self.semantic.events() {
            semantic.reduce(reduction);
        }
    }
}

// The lexer has already consumed the two dashes and validated any long
// delimiter. Most short comments can be rejected by their first or last byte.
#[inline(always)]
fn starts_group(source: &str, span: Span, long: bool) -> bool {
    let body = &source.as_bytes()[span.start as usize + 2..span.end as usize];
    if long {
        let open = 1 + body[1..].iter().take_while(|&&b| b == b'=').count();
        return body[open + 1..]
            .iter()
            .find(|&&b| !matches!(b, b' ' | b'\t'))
            == Some(&b'@');
    }
    if body.first() == Some(&b'-') {
        return span_text(source, span)[3..]
            .trim_start()
            .starts_with(['@', '|']);
    }
    // A final whitespace-only line is trimmed by the annotation grammar.
    matches!(body.last(), Some(b' ' | b'\t')) && body.iter().all(|b| matches!(b, b' ' | b'\t'))
}

fn adjacent(source: &str, start: u32, end: u32) -> bool {
    let gap = &source.as_bytes()[start as usize..end as usize];
    let horizontal = |b: &u8| matches!(b, b' ' | b'\t');
    let start = gap.iter().position(|b| !horizontal(b)).unwrap_or(gap.len());
    let rest = match &gap[start..] {
        [] => return true,
        [b'\r', b'\n', rest @ ..] | [b'\n', b'\r', rest @ ..] | [b'\r' | b'\n', rest @ ..] => rest,
        _ => return false,
    };
    rest.iter().all(horizontal)
}

#[test]
fn plain_and_disabled_comments_never_open_annotation_groups() {
    for (kind, text, enabled) in [
        (K::Comment, "-- @type T", true),
        (K::Comment, "-- café 😀", true),
        (K::LongComment, "--[[---@field v number]]", true),
        (K::LongComment, "--[=[ ordinary ]=]", true),
        (K::Comment, "---@type fun()", false),
        (K::LongComment, "--[==[@as T]==]", false),
    ] {
        let lua = Lua::default().with_annotations(enabled);
        let mut sink = Highlight::new(text, lua, syntax::Collector::new(text), ());
        sink.push_comment(kind, (0..text.len() as u32).into(), 0);
        assert!(sink.comments.is_none(), "{text}");
    }
}
