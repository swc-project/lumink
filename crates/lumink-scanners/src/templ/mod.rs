//! Go at file scope, HTML inside a component body. The host consumes each
//! complete Go hole before resuming markup, including in unquoted attributes.

mod body;
mod declarations;
mod go;
mod vscode;

use crate::{
    html::Token as Html,
    markup::{self, Kind, NAMES},
    projection::{Scopes, Sink},
};
use std::ops::Range;
use vscode::vscode;

crate::languages! {
    @host
    /// Go templ components, including calls with children and dynamic attributes.
    ///
    /// Name roles are lexical. Code fragments do not require a complete Go file
    /// or participate in the dedicated Go adapter's semantic analysis.
    struct Templ => "templ";
}

fn root(_: Templ) -> Scopes {
    &["source.templ"]
}

#[derive(Clone, Copy, PartialEq)]
enum Definition {
    Html,
    Css,
    Script,
}

#[derive(Clone, Copy, PartialEq)]
enum Block {
    If,
    ElseIf,
    Else,
    For,
    Switch,
    Children,
}

#[derive(Clone, Copy, PartialEq)]
enum Hole {
    Value,
    Render,
    Raw,
}

#[derive(Clone, Copy)]
enum Part<'s> {
    Markup(markup::Fragment<'s>),
    Go(go::Token<'s>),
    Capture(Kind),
    Definition(Definition),
    Params(Definition),
    TypeParams,
    Body(Definition),
    Keyword,
    Component,
    At,
    Import,
    Arguments,
    ChildBrace(bool),
    Block(Block),
    Head(Block),
    Content(Block),
    Case(bool),
    AttributeBlock(Block),
    AttributeHead(Block),
    AttributeContent(Block),
    Hole(Hole),
    Start(Hole),
    End(Hole),
    RenderMark,
    Property,
    PropertyName,
    CssExpression,
    CssConstant,
    CssValue,
    Semicolon,
    TagName(&'s str),
    Attribute(bool),
    IdEquals,
    IdText,
    Doctype,
    SgmlMark,
}

// makifdb/zed-templ 0.0.11, languages/templ/highlights.scm (4bfe36be).
// Its tag capture covers the entire tag, including nested attribute captures.
fn zed(_: Templ, part: Part<'_>) -> Option<Kind> {
    Some(match part {
        Part::Markup(fragment) => match fragment.html() {
            Some(Html::Tag(..)) => Kind::Tag,
            Some(Html::Comment) => Kind::Comment,
            Some(Html::Quoted(q)) if q != 0 => Kind::String,
            Some(_) => return None,
            None => return fragment.zed(),
        },
        Part::Go(token) => return token.zed(),
        Part::Capture(kind) => kind,
        Part::Attribute(_) => Kind::Attribute,
        Part::Keyword => Kind::Keyword,
        Part::Component => Kind::Function,
        Part::At => Kind::Operator,
        Part::Hole(Hole::Value) => Kind::Method,
        Part::Hole(Hole::Render) => Kind::Call,
        Part::PropertyName => Kind::Property,
        Part::CssValue => Kind::String,
        Part::ChildBrace(_) => Kind::Bracket,
        _ => return None,
    })
}

fn scan<'s>(_: Templ, source: &'s str, sink: &mut impl Sink<Part<'s>>) {
    let Some(first) = declarations::until_body(source, 0, sink) else {
        return;
    };
    // The first component body starts the HTML cursor. On its closing brace
    // the callback consumes top-level Go up to the next component, keeping
    // Go comparisons, comments and raw strings away from HTML recognition.
    let source = &source[first..];
    let mut state = body::State::default();
    let mut region = sink.region(first, std::convert::identity);
    let mut host = Host {
        source,
        sink: &mut region,
        text: Some(0),
        context: Context::Plain,
        content: false,
        tag_depth: 0,
        conditions: 0,
    };
    markup::scan(
        source,
        &mut host,
        Part::Markup,
        b"{}@/ifscde",
        |at, place, out| {
            let end = state.inject(source, at, place, out)?;
            if place == markup::Place::Text {
                out.text = Some(end);
            }
            Some(end)
        },
    );
    host.flush(source.len());
    state.finish(source.len(), host.sink);
}

#[derive(Clone, Copy, PartialEq)]
enum Context {
    Plain,
    Id,
    Doctype,
}

/// Adapt plain HTML boundaries to templ's text nodes and extra value scopes.
struct Host<'s, 'o, S> {
    source: &'s str,
    sink: &'o mut S,
    text: Option<usize>,
    context: Context,
    content: bool,
    tag_depth: usize,
    conditions: usize,
}

impl<'s, S: Sink<Part<'s>>> Host<'s, '_, S> {
    /// Attribute conditionals enclose sibling attributes. Keep their stack
    /// private to this tag, even when an unfinished conditional hits EOF.
    fn open_condition(&mut self, block: Block, start: usize, keyword: Range<usize>, brace: usize) {
        self.conditions += 1;
        if self.conditions > body::MAX_DEPTH {
            go::scan(self.source, keyword.start..brace + 1, false, self.sink);
            return;
        }
        self.sink.open(Part::AttributeBlock(block), start);
        let stop = keyword.end;
        go::scan(self.source, keyword, false, self.sink);
        self.sink.open(Part::AttributeHead(block), stop);
        go::scan(self.source, stop..brace, false, self.sink);
        self.sink.token(Part::ChildBrace(true), brace..brace + 1);
        self.sink.close(brace + 1);
        self.sink.open(Part::AttributeContent(block), brace + 1);
    }

    fn close_condition(&mut self, end: usize) {
        if self.conditions == 0 {
            return;
        }
        self.conditions -= 1;
        if self.conditions < body::MAX_DEPTH {
            self.sink.close(end);
            self.sink.close(end);
        }
    }

    fn finish_conditions(&mut self, end: usize) {
        while self.conditions != 0 {
            self.close_condition(end);
        }
    }

    fn flush(&mut self, at: usize) {
        let Some(start) = self.text.take() else {
            return;
        };
        if start >= at {
            return;
        }
        let tail = self.source[start..at].trim_ascii_start();
        let value = tail.trim_ascii_end();
        if !value.is_empty() {
            let from = at - tail.len();
            for kind in [Kind::SpecialString, Kind::TextLiteral] {
                self.sink
                    .token(Part::Capture(kind), from..from + value.len());
            }
        }
    }
}

impl<'s, S: Sink<Part<'s>>> Sink<Part<'s>> for Host<'s, '_, S> {
    const SCOPES: bool = S::SCOPES;

    fn embedded(&mut self, language: &'static str, range: Range<usize>) {
        self.sink.embedded(language, range);
    }

    fn open(&mut self, part: Part<'s>, start: usize) {
        self.flush(start);
        if self.tag_depth != 0 {
            self.tag_depth += 1;
        }
        if let Part::Markup(fragment) = part {
            self.context = match fragment.html() {
                Some(Html::Tag(..)) => {
                    self.tag_depth = 1;
                    Context::Plain
                }
                Some(Html::Doctype) => Context::Doctype,
                Some(Html::Attribute("id")) => Context::Id,
                Some(Html::Attribute(_)) => Context::Plain,
                _ => self.context,
            };
        }
        self.sink.open(part, start);
    }
    fn token(&mut self, part: Part<'s>, mut range: Range<usize>) {
        // Entity spellings in a text node belong to the same literal.
        if self.text.is_some()
            && let Part::Markup(f) = part
            && matches!(f.html(), Some(Html::Entity(..) | Html::EntityMark))
        {
            return;
        }
        self.flush(range.start);
        let role = match part {
            Part::Markup(fragment) => match fragment.html() {
                Some(Html::AttributeName) => {
                    if self.source[range.clone()].ends_with('?')
                        && self.source[range.end..].starts_with('=')
                    {
                        range.end -= 1;
                    }
                    self.sink
                        .token(Part::Capture(Kind::TagAttribute), range.clone());
                    Part::Attribute(self.context == Context::Id)
                }
                Some(Html::Equals) if self.context == Context::Id => Part::IdEquals,
                Some(Html::QuoteBegin | Html::TagBegin) if self.context != Context::Plain => {
                    let start = range.end;
                    let (mark, content) = if self.context == Context::Id {
                        (part, Part::IdText)
                    } else {
                        (Part::SgmlMark, Part::Doctype)
                    };
                    self.sink.token(mark, range);
                    self.sink.open(content, start);
                    self.content = true;
                    return;
                }
                Some(Html::QuoteEnd | Html::TagEnd) if self.content => {
                    self.sink.close(range.start);
                    self.content = false;
                    if self.context == Context::Id {
                        part
                    } else {
                        Part::SgmlMark
                    }
                }
                Some(Html::TagEnd) => {
                    self.finish_conditions(range.start);
                    self.text = Some(range.end);
                    part
                }
                _ => part,
            },
            _ => part,
        };
        self.sink.token(role, range);
    }
    fn close(&mut self, end: usize) {
        if self.content {
            self.sink.close(end);
            self.content = false;
        }
        if self.tag_depth != 0 {
            self.tag_depth -= 1;
            if self.tag_depth == 0 {
                self.finish_conditions(end);
            }
        }
        self.context = Context::Plain;
        self.sink.close(end);
    }
}
