//! Streaming LuaCATS and EmmyLua annotations. Parse adjacent short comments
//! or a single long comment from the Lua token stream. Spans are absolute,
//! including for indented continuations. No source text or type tree is copied.
//!
//! Lexical events give a token's immediate role. Postfix [Type] events describe
//! how the types fit together for consumers that need declaration information.
//! [parse] and [parse_with] report syntax only. Set [ParseOptions::reductions]
//! for type information. A [Buffer] can be reused across groups in one file.

use crate::{SourceTooLarge, Span};

mod cursor;
mod tags;
mod types;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Name {
    Class,
    Alias,
    Enum,
    Base,
    Type,
    Generic,
    Parameter,
    Return,
    FunctionParameter,
    FunctionReturn,
    Field,
    ObjectField,
    Flag,
    Diagnostic,
    DiagnosticCode,
    Meta,
    Operator,
    Cast,
    Namespace,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Name(Span),
    Literal(Span),
    /// One-based Lua index in a tuple.
    Position(u32),
    StringIndex,
    NumberIndex,
    AnyIndex,
    Missing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cast {
    Replace,
    Add,
    Remove,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Base,
    Alias(Span),
    Field(Key),
    Parameter(Span),
    Vararg,
    Return,
    VariadicReturn,
    Local,
    As,
    Cast(Span, Cast),
    Overload,
    Call,
    Discard,
}

/// A name, literal or open object starts an operand. Array wraps one operand.
/// Function consumes its return types in source order and produces one operand.
/// Member adds the last operand to the object underneath it.
/// Union combines a flat list of operands. Apply consumes a completed type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    Named,
    Unknown,
    Object,
    Array,
    /// The last return type repeats when the signature ends in a vararg.
    Function {
        returns: u32,
        variadic: bool,
    },
    Member(Key),
    Union(u32),
    Apply(Target),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    /// The outer comment, with the end of its ordinary comment prefix.
    Comment {
        prefix: u32,
    },
    LongComment {
        prefix: u32,
    },
    /// Whitespace after the last annotation, outside the comment.
    TrailingSpace,
    Tag,
    Continuation,
    Name(Name),
    Vararg,
    Optional(Name),
    Bracket,
    Delimiter,
    Modifier,
    TypeKeyword,
    Function,
    Async,
    Number,
    Boolean,
    String,
    LiteralString,
    Nil,
    ProseMarker,
    Module,
    /// A possibly qualified literal type and its backtick-delimited part.
    Template(Span),
    Flags,
    Version,
    See,
    CastOperator,
    /// Outer cast block, including the type events preceding this event.
    CastBlock,
    VariantDescription,
    Description,
    Type(Type),
    NestingLimit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub kind: EventKind,
    pub span: Span,
}

pub trait Sink {
    fn event(&mut self, event: Event);
}

impl<F: FnMut(Event)> Sink for F {
    #[inline]
    fn event(&mut self, event: Event) {
        self(event);
    }
}

pub fn parse(source: &str, mut emit: impl FnMut(Event)) -> Result<(), SourceTooLarge> {
    parse_with(source, &mut emit)
}

pub fn parse_with(source: &str, sink: &mut (impl Sink + ?Sized)) -> Result<(), SourceTooLarge> {
    parse_with_options(source, ParseOptions::default(), sink)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ParseOptions {
    /// Absolute UTF-8 byte offset of this comment group in its file.
    pub offset: u32,
    /// Include [EventKind::Type] events in postfix order.
    pub reductions: bool,
}

pub fn parse_with_options(
    source: &str,
    options: ParseOptions,
    sink: &mut (impl Sink + ?Sized),
) -> Result<(), SourceTooLarge> {
    for &event in Buffer::default().parse(source, options)? {
        sink.event(event);
    }
    Ok(())
}

/// Scratch space for one comment group. Returned spans refer to the original
/// file. Both the length and the absolute end are checked before emission.
#[derive(Debug, Default)]
pub struct Buffer {
    events: Vec<Event>,
}

impl Buffer {
    pub fn parse(
        &mut self,
        source: &str,
        options: ParseOptions,
    ) -> Result<&[Event], SourceTooLarge> {
        let ParseOptions { offset, reductions } = options;
        let len = u32::try_from(source.len()).map_err(|_| SourceTooLarge)?;
        let end = offset.checked_add(len).ok_or(SourceTooLarge)?;
        self.events.clear();
        let mut parser = Parser {
            events: &mut self.events,
            reductions,
            tail: source,
            rest: "",
            end,
            last: offset,
            limit: end,
            depth: 0,
            long: false,
        };
        parser.group(source, offset);
        Ok(&self.events)
    }
}

use EventKind as E;
use Name as N;
use Target as To;

struct Parser<'a, 's> {
    events: &'s mut Vec<Event>,
    reductions: bool,
    // Both slices borrow the source. Only the current physical line is
    // visible until the grammar explicitly asks for a continuation.
    tail: &'a str,
    rest: &'a str,
    end: u32,
    limit: u32,
    last: u32,
    depth: u32,
    long: bool,
}

impl<'a> Parser<'a, '_> {
    fn group(&mut self, source: &'a str, offset: u32) {
        if let Some(open) = source.strip_prefix("--[") {
            let content = open.trim_start_matches('=');
            if let Some(body) = content.strip_prefix('[') {
                let body = cursor::trim_indent(body);
                let prefix = if body.starts_with('@') {
                    self.end - body.len() as u32
                } else {
                    self.end
                };
                self.emit(E::LongComment { prefix }, (offset..self.end).into());
                let equals = &open[..open.len() - content.len()];
                let inside = body
                    .strip_suffix(']')
                    .and_then(|s| s.strip_suffix(equals))
                    .and_then(|s| s.strip_suffix(']'))
                    .unwrap_or(body);
                self.long = true;
                self.tail = "";
                self.rest = inside;
                self.end -= (body.len() - inside.len()) as u32;
                if inside.starts_with('@') {
                    self.tag();
                }
                return;
            }
        }
        while !self.tail.is_empty() {
            self.line();
            if self.at(b'@') {
                self.tag();
            } else if self.at(b'|') {
                // A leading pipe in prose carries the documentation overlay,
                // but only a pending type can make it a union alternative.
                let head = self.rest.split_whitespace().next().unwrap_or("|");
                self.token(E::ProseMarker, head.len());
                self.describe();
            } else {
                self.rest = "";
            }
        }
    }
}

#[cfg(test)]
mod tests;
