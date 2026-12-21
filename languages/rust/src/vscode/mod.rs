//! TextMate scope stacks projected from the lossless Rust parser tokens.
//!
//! The contexts below describe the measured VS Code Rust syntax vocabulary.
//! They do not load or evaluate a TextMate grammar. Tokens, including recovery
//! tokens and macro bodies, all come from the same parse used by the adapter.

mod lexical;
mod literals;
mod structure;

use std::num::NonZeroU32;

use lumink_core::{ByteRange, InvalidOutput, VscodeSyntax};
use ra_ap_syntax::{AstNode, SyntaxKind, ast};

use crate::collect::{Input, Sink};

use lexical::{function_name, mark_turbofish_calls, punctuation};
use scope_ids::{Builder, Scopes, scopes};

lumink_scope_macros::scope_catalog!(crate::vscode);

struct Layer {
    range: ByteRange,
    scopes: Scopes,
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Plain,
    GenericCall,
    PointerQualifier,
    Comparison,
}

#[derive(Clone, Copy)]
struct Token<'a> {
    kind: SyntaxKind,
    role: Role,
    item_end: bool,
    call_end: Option<NonZeroU32>,
    block_depth: u32,
    start: u32,
    text: &'a str,
}

impl Token<'_> {
    fn end(self) -> u32 {
        self.start + self.text.len() as u32
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Region {
    Root,
    Function,
    Call,
    Attribute,
    Use,
    Import,
    Type,
    Boxed,
}

impl Region {
    fn functions(self) -> bool {
        matches!(self, Self::Root | Self::Function | Self::Call)
    }

    fn constants(self) -> bool {
        self.functions()
    }

    fn variables(self) -> bool {
        matches!(self, Self::Root | Self::Function | Self::Call | Self::Type)
    }

    fn types(self) -> bool {
        self != Self::Import
    }

    fn keywords(self) -> bool {
        self != Self::Boxed
    }

    fn strings(self) -> bool {
        matches!(
            self,
            Self::Root | Self::Function | Self::Call | Self::Attribute
        )
    }

    fn closes(self, text: &str) -> bool {
        match self {
            Self::Root => false,
            Self::Function => matches!(text, "{" | ";"),
            Self::Call => text == ")",
            Self::Attribute => text == "]",
            Self::Use | Self::Import => text == ";",
            Self::Type | Self::Boxed => text == ">",
        }
    }
}

struct Context {
    region: Region,
    layer: Option<usize>,
    call_end: Option<NonZeroU32>,
    block_depth: u32,
}

struct Projection<'a> {
    source: &'a str,
    tokens: Vec<Token<'a>>,
    layers: Vec<Layer>,
    contexts: Vec<Context>,
    covered_until: u32,
    closed_at: Option<u32>,
}

pub(super) fn collect(input: Input<'_>) -> Result<VscodeSyntax, InvalidOutput> {
    let source = input.source;
    let tokens = collect_tokens(input);
    let mut projection = Projection {
        source,
        layers: Vec::with_capacity(tokens.len()),
        tokens,
        contexts: vec![Context {
            region: Region::Root,
            layer: None,
            call_end: None,
            block_depth: 0,
        }],
        covered_until: 0,
        closed_at: None,
    };
    projection.add((0..source.len() as u32).into(), scopes!("source.rust"));
    projection
        .project()
        .into_iter()
        .map(|layer| (layer.range, layer.scopes))
        .collect::<Builder>()
        .finish(source)
}

fn collect_tokens(input: Input<'_>) -> Vec<Token<'_>> {
    let mut buffer = TokenBuffer {
        source: input.source,
        tokens: Vec::new(),
        path: Vec::new(),
        blocks: 0,
        generic_callee: None,
    };
    input.walk(&mut buffer);
    buffer.tokens
}

struct TokenBuffer<'a> {
    source: &'a str,
    tokens: Vec<Token<'a>>,
    path: Vec<(SyntaxKind, usize)>,
    blocks: u32,
    generic_callee: Option<usize>,
}

impl Sink for TokenBuffer<'_> {
    fn reserve(&mut self, tokens: usize) {
        self.tokens.reserve(tokens);
    }

    fn enter(&mut self, kind: SyntaxKind) {
        let first = if kind == SyntaxKind::ARG_LIST {
            // Remember the callee rather than the opening parenthesis.
            self.generic_callee
                .take()
                .unwrap_or_else(|| self.tokens.len().saturating_sub(1))
        } else {
            self.tokens.len()
        };
        self.path.push((kind, first));
        self.blocks += u32::from(kind == SyntaxKind::STMT_LIST);
    }

    fn exit(&mut self) {
        let (kind, first) = self.path.pop().expect("balanced parser events");
        self.blocks -= u32::from(kind == SyntaxKind::STMT_LIST);
        let parent = self.path.last().map(|&(kind, _)| kind);
        if kind == SyntaxKind::GENERIC_ARG_LIST {
            // Only the actual argument list can decide whether this
            // is a call. Another `>(` later on the line is unrelated.
            if first != 0
                && let Some(last) = self.tokens.last()
                && last.text == ">"
                && self.source[last.end() as usize..].starts_with('(')
                && self.source[self.tokens[first - 1].end() as usize..].starts_with("::<")
            {
                self.tokens[first - 1].role = Role::GenericCall;
                self.generic_callee = Some(first - 1);
            }
        } else if kind == SyntaxKind::ARG_LIST {
            if let Some(last) = self.tokens.last()
                && last.text == ")"
            {
                self.tokens[first].call_end = NonZeroU32::new(last.end());
            }
        } else if kind == SyntaxKind::TOKEN_TREE && parent != Some(SyntaxKind::TOKEN_TREE) {
            // Macro bodies have no generic argument nodes.
            mark_turbofish_calls(self.source, &mut self.tokens[first..]);
        } else if self.blocks == 0
            && ast::Item::can_cast(kind)
            && matches!(
                parent,
                Some(
                    SyntaxKind::SOURCE_FILE
                        | SyntaxKind::ITEM_LIST
                        | SyntaxKind::ASSOC_ITEM_LIST
                        | SyntaxKind::EXTERN_ITEM_LIST
                )
            )
            && let Some(token) = self.tokens.last_mut()
        {
            // Bound unclosed scopes at sibling items. Local items can
            // occur inside a call argument and must keep its context.
            token.item_end = true;
        }
    }

    fn token(&mut self, kind: SyntaxKind, range: ByteRange) {
        self.generic_callee = None;
        let start = range.start;
        let text = &self.source[start as usize..range.end as usize];
        let role = match (kind, self.path.last().map(|&(kind, _)| kind)) {
            (SyntaxKind::CONST_KW, Some(SyntaxKind::PTR_TYPE)) => Role::PointerQualifier,
            (SyntaxKind::L_ANGLE | SyntaxKind::R_ANGLE, Some(SyntaxKind::BIN_EXPR)) => {
                Role::Comparison
            }
            _ => Role::Plain,
        };
        if text.len() > 1 && kind.is_punct() {
            // Native compound punctuation can cross a scope boundary, such as
            // the two closing angles in a nested parameterized type.
            for (offset, character) in text.char_indices() {
                let start = start + offset as u32;
                let end = start + character.len_utf8() as u32;
                self.tokens.push(Token {
                    kind,
                    role,
                    item_end: false,
                    call_end: None,
                    block_depth: self.blocks,
                    start,
                    text: &self.source[start as usize..end as usize],
                });
            }
        } else {
            self.tokens.push(Token {
                kind,
                role,
                item_end: false,
                call_end: None,
                block_depth: self.blocks,
                start,
                text,
            });
        }
    }
}

impl Projection<'_> {
    fn add(&mut self, range: ByteRange, scopes: Scopes) {
        if range.start < range.end && !scopes.is_empty() {
            self.layers.push(Layer { range, scopes });
        }
    }

    fn leaf(&mut self, index: usize, scopes: Scopes) {
        let token = self.tokens[index];
        self.add((token.start..token.end()).into(), scopes);
    }

    fn enter(&mut self, token: Token<'_>, region: Region, scopes: Scopes) {
        let layer = if scopes.is_empty() {
            None
        } else {
            let index = self.layers.len();
            self.add(
                ByteRange {
                    start: token.start,
                    end: self.source.len() as u32,
                },
                scopes,
            );
            Some(index)
        };
        self.contexts.push(Context {
            region,
            layer,
            call_end: token.call_end,
            block_depth: token.block_depth,
        });
    }

    fn close(&mut self, end: u32) {
        self.closed_at = Some(end);
        if let Some(context) = self.contexts.pop()
            && let Some(index) = context.layer
        {
            self.layers[index].range.end = end;
        }
    }

    fn after_space(&self, index: usize) -> Option<usize> {
        let next = index + 1;
        (self.tokens.get(next)?.kind == SyntaxKind::WHITESPACE)
            .then_some(next + 1)
            .filter(|&next| next < self.tokens.len())
    }

    fn skip_to(&self, mut index: usize, end: u32) -> usize {
        while self
            .tokens
            .get(index)
            .is_some_and(|token| token.start < end)
        {
            index += 1;
        }
        index
    }

    fn project(mut self) -> Vec<Layer> {
        let mut index = 0;
        while index < self.tokens.len() {
            if index != 0 && self.tokens[index - 1].item_end {
                while self.contexts.len() > 1 {
                    self.close(self.tokens[index - 1].end());
                }
            }
            let token = self.tokens[index];
            if token.kind == SyntaxKind::WHITESPACE {
                index += 1;
                continue;
            }
            self.covered_until = token.end();
            let context = self.contexts.last().expect("root context");
            // Statements in a block argument keep the call layer, but have
            // their own declarations, imports and expression contexts.
            let region =
                if context.region == Region::Call && token.block_depth > context.block_depth {
                    Region::Root
                } else {
                    context.region
                };
            if matches!(
                token.kind,
                SyntaxKind::COMMENT | SyntaxKind::INNER_DOC_COMMENT | SyntaxKind::OUTER_DOC_COMMENT
            ) {
                self.comment(token);
                index += 1;
                continue;
            }
            if region.closes(token.text)
                && context.call_end.is_none_or(|end| token.end() == end.get())
            {
                let scopes = if region == Region::Attribute {
                    scopes!("punctuation.brackets.attribute.rust")
                } else {
                    punctuation(token.text)
                };
                self.leaf(index, scopes);
                self.close(token.end());
                index += 1;
                continue;
            }
            // Delimiters that did not close a context have no operator or name role.
            if matches!(token.text, "," | ";" | "(" | ")" | "{" | "}" | "[" | "]") {
                self.leaf(index, punctuation(token.text));
                index += 1;
                continue;
            }
            if region == Region::Root
                && let Some(next) = self.root_construct(index)
            {
                index = next;
                continue;
            }
            if matches!(region, Region::Root | Region::Call) && token.text == "#" {
                let tail = &self.source[token.end() as usize..];
                let length = if tail.starts_with("![") {
                    3
                } else if tail.starts_with('[') {
                    2
                } else {
                    0
                };
                if length != 0 {
                    self.enter(token, Region::Attribute, scopes!("meta.attribute.rust"));
                    self.leaf(index, scopes!("punctuation.definition.attribute.rust"));
                    self.add(
                        (token.start + length - 1..token.start + length).into(),
                        scopes!("punctuation.brackets.attribute.rust"),
                    );
                    index = self.skip_to(index + 1, token.start + length);
                    continue;
                }
            }
            if region == Region::Root
                && token.text == "fn"
                && let Some(name) = self.after_space(index)
            {
                let name_token = self.tokens[name];
                let opening = self.source.as_bytes().get(name_token.end() as usize);
                if (name_token.kind == SyntaxKind::IDENT || function_name(name_token.text))
                    && matches!(opening, Some(b'(' | b'<'))
                {
                    self.enter(
                        token,
                        Region::Function,
                        scopes!("meta.function.definition.rust"),
                    );
                    self.leaf(index, scopes!("keyword.other.fn.rust"));
                    self.leaf(name, scopes!("entity.name.function.rust"));
                    self.add(
                        (name_token.end()..name_token.end() + 1).into(),
                        if opening == Some(&b'(') {
                            scopes!("punctuation.brackets.round.rust")
                        } else {
                            scopes!("punctuation.brackets.angle.rust")
                        },
                    );
                    index = self.skip_to(name + 1, name_token.end() + 1);
                    continue;
                }
            }
            if self.word(index, region) {
                index = self.skip_to(index + 1, self.covered_until);
                continue;
            }
            match token.kind {
                SyntaxKind::STRING
                | SyntaxKind::BYTE_STRING
                | SyntaxKind::C_STRING
                | SyntaxKind::CHAR
                | SyntaxKind::BYTE
                    if region.strings() =>
                {
                    self.string(token);
                }
                SyntaxKind::INT_NUMBER | SyntaxKind::FLOAT_NUMBER if region.constants() => {
                    self.number(token);
                }
                SyntaxKind::INT_NUMBER | SyntaxKind::FLOAT_NUMBER if region.variables() => {
                    if token.text.bytes().all(|byte| {
                        byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'
                    }) {
                        self.leaf(index, scopes!("variable.other.rust"));
                    }
                }
                SyntaxKind::LIFETIME_IDENT if region != Region::Import => {
                    if token.text[1..].is_ascii() {
                        self.add(
                            (token.start..token.start + 1).into(),
                            scopes!("punctuation.definition.lifetime.rust"),
                        );
                        self.add(
                            (token.start + 1..token.end()).into(),
                            scopes!("entity.name.type.lifetime.rust"),
                        );
                    }
                }
                _ => {
                    let (length, scopes) = self.operator(index, region);
                    self.add((token.start..token.start + length).into(), scopes);
                    index = self.skip_to(index + 1, token.start + length);
                    continue;
                }
            }
            index = self.skip_to(index + 1, self.covered_until);
        }
        self.layers
    }
}
