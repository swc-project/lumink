//! Native CST projection of VS Code's bundled Lua scopes.
//!
//! Function headers and declarations supply context; original parser tokens
//! supply lexical leaves. Production never loads or interprets a grammar.

mod comments;
mod lexical;

use emmylua_parser::{LuaSyntaxKind as N, LuaSyntaxNode, LuaSyntaxToken, LuaTokenKind as T};
use lumink_core::{ByteRange, InvalidOutput, VscodeSyntax};
use scope_ids::{Builder, Scopes, scopes};

lumink_scope_macros::scope_catalog!(crate::vscode);

struct Header {
    range: ByteRange,
    parameters: ByteRange,
}

struct Comment {
    range: ByteRange,
    tags: Vec<(ByteRange, N)>,
}

pub(super) struct Collector<'source> {
    source: &'source str,
    layers: Vec<(ByteRange, Scopes)>,
    headers: Vec<Header>,
    reserved: Vec<ByteRange>,
    comments: Vec<Comment>,
}

impl<'source> Collector<'source> {
    pub fn new(source: &'source str) -> Self {
        #[cfg(test)]
        crate::collect::record_syntax_collection();
        Self {
            source,
            layers: Vec::new(),
            headers: Vec::new(),
            reserved: Vec::new(),
            comments: Vec::new(),
        }
    }

    pub fn into_projection(self) -> Projection<'source> {
        let mut plan = Builder::new();
        plan.push_layer((0..self.source.len() as u32).into(), scopes!("source.lua"));
        Projection {
            source: self.source,
            plan,
            layers: self.layers.into_iter().peekable(),
            comments: self.comments.into_iter().peekable(),
            headers: self.headers,
            reserved: self.reserved,
            header_index: 0,
            reserved_index: 0,
            consumed: 0,
        }
    }
}

impl crate::walk::Pass for Collector<'_> {
    fn node(&mut self, node: &LuaSyntaxNode) {
        let range = node_range(node);
        if let Some(comment) = self.comments.last_mut()
            && range.start < comment.range.end
        {
            let kind = node.kind().to_syntax();
            if comments::annotation(kind) {
                comment.tags.push((range, kind));
            }
            return;
        }
        match node.kind().to_syntax() {
            N::FuncStat | N::LocalFuncStat => {
                if let Some(closure) = node
                    .children()
                    .find(|node| node.kind().to_syntax() == N::ClosureExpr)
                {
                    header(&mut self.layers, &mut self.headers, range.start, &closure);
                }
            }
            N::ClosureExpr => {
                if node
                    .children_with_tokens()
                    .filter_map(|element| element.into_token())
                    .any(|token| token.kind().to_token() == T::TkFunction)
                {
                    header(&mut self.layers, &mut self.headers, range.start, node);
                }
            }
            N::LabelStat => {
                self.layers.push((range, scopes!("string.tag.lua")));
                for token in node
                    .children_with_tokens()
                    .filter_map(|element| element.into_token())
                {
                    if token.kind().to_token() == T::TkDbColon {
                        let scopes: Scopes = if token_range(&token).start == range.start {
                            scopes!("punctuation.section.embedded.begin.lua")
                        } else {
                            scopes!("punctuation.section.embedded.end.lua")
                        };
                        self.layers.push((token_range(&token), scopes));
                    }
                }
                self.reserved.push(range);
            }
            N::Attribute => {
                self.layers
                    .push((range, scopes!("storage.type.attribute.lua")));
                self.reserved.push(range);
            }
            N::Comment => {
                self.comments.push(Comment {
                    range,
                    tags: Vec::new(),
                });
                self.reserved.push(range);
            }
            _ => {}
        }
    }
}

pub(super) struct Projection<'source> {
    source: &'source str,
    plan: Builder,
    layers: std::iter::Peekable<std::vec::IntoIter<(ByteRange, Scopes)>>,
    comments: std::iter::Peekable<std::vec::IntoIter<Comment>>,
    headers: Vec<Header>,
    reserved: Vec<ByteRange>,
    header_index: usize,
    reserved_index: usize,
    consumed: u32,
}

impl Projection<'_> {
    pub fn token(&mut self, token: &LuaSyntaxToken) {
        let range = token_range(token);
        // Replay the CST contexts at their first leaf, before its lexical scope.
        while let Some((context, scopes)) = self.layers.next_if(|(r, _)| r.start <= range.start) {
            self.plan.push_layer(context, scopes);
        }
        while let Some(comment) = self.comments.next_if(|c| c.range.start <= range.start) {
            comments::collect(&mut self.plan, comment.range, &comment.tags, self.source);
        }
        while self
            .reserved
            .get(self.reserved_index)
            .is_some_and(|region| region.end <= range.start)
        {
            self.reserved_index += 1;
        }
        if range.start < self.consumed
            || self
                .reserved
                .get(self.reserved_index)
                .is_some_and(|region| region.start <= range.start && range.end <= region.end)
        {
            return;
        }
        while self
            .headers
            .get(self.header_index)
            .is_some_and(|header| header.range.end <= range.start)
        {
            self.header_index += 1;
        }
        let context = self
            .headers
            .get(self.header_index)
            .filter(|header| header.range.start <= range.start && range.end <= header.range.end);
        let kind = token.kind().to_token();
        if let Some(context) = context {
            if kind == T::TkName {
                let scopes: Scopes = if range.start >= context.parameters.start {
                    scopes!("variable.parameter.function.lua")
                } else if suffix(self.source, range.end).starts_with(':') {
                    scopes!("entity.name.class.lua")
                } else {
                    scopes!("entity.name.function.lua")
                };
                self.plan.push_layer(range, scopes);
                return;
            }
            let scopes: Scopes = match kind {
                T::TkLeftParen => scopes!("punctuation.definition.parameters.begin.lua"),
                T::TkRightParen => scopes!("punctuation.definition.parameters.finish.lua"),
                T::TkComma => scopes!("punctuation.separator.arguments.lua"),
                T::TkDots => scopes!(),
                _ => lexical::classify(kind),
            };
            self.plan.push_layer(range, scopes);
            return;
        }
        if kind == T::TkName {
            if let Some((range, scopes)) = library(token, self.source) {
                self.consumed = range.end;
                self.plan.push_layer(range, scopes);
            } else {
                let scopes = name(token, self.source);
                self.plan.push_layer(range, scopes);
            }
        } else if matches!(kind, T::TkString | T::TkLongString) {
            lexical::string(&mut self.plan, self.source, range, kind == T::TkLongString);
        } else if matches!(kind, T::TkInt | T::TkFloat | T::TkComplex) {
            lexical::number(&mut self.plan, self.source, range);
        } else if kind == T::TkShebang {
            self.plan
                .push_layer(range, scopes!("comment.line.shebang.lua"));
            self.plan.push_layer(
                (range.start..(range.start + 2).min(range.end)).into(),
                scopes!("punctuation.definition.comment.lua"),
            );
        } else if kind == T::TkGoto
            && token
                .parent()
                .is_some_and(|node| node.kind().to_syntax() == N::GotoStat)
        {
            self.plan
                .push_layer(range, scopes!("keyword.control.goto.lua"));
        } else {
            self.plan.push_layer(range, lexical::classify(kind));
        }
    }

    pub fn finish(self, source: &str) -> Result<VscodeSyntax, InvalidOutput> {
        let Self {
            plan,
            headers,
            reserved,
            ..
        } = self;
        drop((headers, reserved));
        plan.finish(source)
    }
}

fn header(
    layers: &mut Vec<(ByteRange, Scopes)>,
    headers: &mut Vec<Header>,
    start: u32,
    closure: &LuaSyntaxNode,
) {
    let Some(parameters) = closure
        .children()
        .find(|node| node.kind().to_syntax() == N::ParamList)
    else {
        return;
    };
    let parameters = node_range(&parameters);
    let range = ByteRange {
        start,
        end: parameters.end,
    };
    layers.push((range, scopes!("meta.function.lua")));
    layers.push((parameters, scopes!("meta.parameter.lua")));
    headers.push(Header { range, parameters });
}

fn name(token: &LuaSyntaxToken, source: &str) -> Scopes {
    let range = token_range(token);
    let next = suffix(source, range.end);
    let parent = token.parent().map(|node| node.kind().to_syntax());
    if parent == Some(N::GotoStat) {
        return scopes!("string.tag.lua");
    }
    let member = matches!(
        source
            .as_bytes()
            .get(range.start.saturating_sub(1) as usize),
        Some(b'.' | b':')
    );
    if !member {
        if matches!(token.text(), "_G" | "_ENV" | "_VERSION") {
            return scopes!("constant.language.lua");
        }
        if token.text() == "self" {
            return scopes!("variable.language.self.lua");
        }
        let assigned = next.starts_with('=') && !next.starts_with("==");
        if !assigned && lexical::builtin(token.text()) {
            return scopes!("support.function.lua");
        }
        if !assigned && token.text() == "async" {
            return scopes!("entity.name.tag.lua");
        }
    }
    if matches!(next.as_bytes().first(), Some(b'(' | b'{' | b'\'' | b'"')) || next.starts_with("[[")
    {
        return scopes!("support.function.any-method.lua");
    }
    if next.starts_with(':') {
        return scopes!("entity.name.class.lua");
    }
    if next_token(token)
        .filter(|next| next.kind().to_token() == T::TkAssign)
        .and_then(|assign| next_token(&assign))
        .is_some_and(|value| value.kind().to_token() == T::TkFunction)
    {
        return scopes!("entity.name.function.lua");
    }
    if member {
        scopes!("entity.other.attribute.lua")
    } else {
        scopes!("variable.other.lua")
    }
}

fn next_token(token: &LuaSyntaxToken) -> Option<LuaSyntaxToken> {
    let mut next = token.next_token()?;
    while matches!(next.kind().to_token(), T::TkWhitespace | T::TkEndOfLine) {
        next = next.next_token()?;
    }
    Some(next)
}

fn library(token: &LuaSyntaxToken, source: &str) -> Option<(ByteRange, Scopes)> {
    let name = token.parent()?;
    if name.kind().to_syntax() != N::NameExpr {
        return None;
    }
    let index = name.parent()?;
    if index.kind().to_syntax() != N::IndexExpr {
        return None;
    }
    let range = node_range(&index);
    if range.start != token_range(token).start {
        return None;
    }
    let mut parts = index
        .children_with_tokens()
        .filter_map(|element| element.into_token());
    let dot = parts.next()?;
    let property = parts.next()?;
    // Only a contiguous dotted member can be a library spelling. Reject
    // computed indices before inspecting their potentially large expressions.
    if dot.kind().to_token() != T::TkDot
        || property.kind().to_token() != T::TkName
        || token_range(&dot).start != token_range(token).end
        || token_range(&dot).end != token_range(&property).start
        || token_range(&property).end != range.end
    {
        return None;
    }
    let text = &source[range.start as usize..range.end as usize];
    let scopes = lexical::library(text)?;
    let next = suffix(source, range.end);
    if scopes == scopes!("support.function.library.lua")
        && next.starts_with('=')
        && !next.starts_with("==")
    {
        return None;
    }
    Some((range, scopes))
}

fn suffix(source: &str, end: u32) -> &str {
    source[end as usize..].trim_start_matches(char::is_whitespace)
}

fn node_range(node: &LuaSyntaxNode) -> ByteRange {
    let range = node.text_range();
    (u32::from(range.start())..u32::from(range.end())).into()
}

fn token_range(token: &LuaSyntaxToken) -> ByteRange {
    let range = token.text_range();
    (u32::from(range.start())..u32::from(range.end())).into()
}
