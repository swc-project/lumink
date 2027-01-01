//! Angular extends attribute syntax, text and attribute values. Keep the HTML
//! cursor in charge of ordinary tags, comments, raw text and quote boundaries.

mod binding;
mod expression;
mod flow;
mod vscode;

use crate::{
    html::Token,
    markup::{self, Kind, NAMES, Place},
    projection::{Scopes, Sink},
};
use binding::Binding;
use expression::{Context, expression};
use std::ops::Range;
use vscode::vscode;

crate::languages! {
    @host
    /// Angular HTML templates with binding expressions and control-flow blocks.
    ///
    /// Binding names and pipes are recognized from syntax alone. Custom interpolation
    /// delimiters and component metadata are not resolved.
    struct AngularHtml => "angular-html";
}

fn root(_: AngularHtml) -> Scopes {
    &["text.html.derivative"]
}

#[derive(Clone, Copy)]
enum Part<'s> {
    Html(markup::Fragment<'s>),
    Component,
    Binding(Binding),
    Key(Binding),
    KeyBegin,
    KeyName(&'s str),
    KeyEnd,
    KeyDot,
    Property,
    Arguments,
    Equals,
    QuoteBegin,
    QuoteEnd,
    Interpolation,
    Expression,
    Pipe,
    PipeName,
    Array,
    ObjectBrace,
    Colon,
    Conditional,
    Optional,
    MemberObject,
    Boolean(bool),
    Identifier,
    Block,
    Transition,
    BlockKind,
    Control,
    Round,
    Header,
    Brace,
    Body,
    Declaration,
    LetTransition,
    LetKeyword,
    Local,
    Assignment,
    Initializer,
    Terminator,
    Of,
    Track,
    Let,
    Contextual(&'s str),
}

// nathansbradshaw/zed-angular 0.0.7, languages/angular/highlights.scm.
// An interpolation covers both delimiters and its expression. Nested
// captures keep the names and operators available to more specific themes.
fn zed(_: AngularHtml, part: Part<'_>) -> Option<Kind> {
    Some(match part {
        Part::Html(token) => match token.zed()? {
            Kind::HtmlBracket => Kind::Bracket,
            Kind::HtmlDelimiter => Kind::Operator,
            other => other,
        },
        Part::Component => Kind::Type,
        Part::Binding(Binding::Event) => Kind::EventBinding,
        Part::Binding(Binding::Property) => Kind::PropertyBinding,
        Part::KeyBegin | Part::KeyName(_) | Part::KeyEnd => Kind::Binding,
        Part::Equals | Part::Assignment | Part::Pipe => Kind::Operator,
        Part::Interpolation => Kind::Special,
        Part::PipeName => Kind::Function,
        Part::Colon | Part::Optional => Kind::Delimiter,
        Part::ObjectBrace => Kind::Bracket,
        Part::Conditional => Kind::Operator,
        Part::Property | Part::MemberObject => Kind::Property,
        Part::Arguments => Kind::BareParameter,
        Part::Boolean(_) => Kind::Boolean,
        Part::Control | Part::LetKeyword => Kind::Control,
        Part::Transition
        | Part::LetTransition
        | Part::Of
        | Part::Track
        | Part::Let
        | Part::Contextual(_) => Kind::SpecialKeyword,
        Part::Local | Part::Identifier => Kind::Variable,
        Part::Binding(_)
        | Part::Array
        | Part::Key(_)
        | Part::KeyDot
        | Part::QuoteBegin
        | Part::QuoteEnd
        | Part::Block
        | Part::BlockKind
        | Part::Round
        | Part::Brace
        | Part::Body
        | Part::Header
        | Part::Declaration
        | Part::Initializer
        | Part::Terminator
        | Part::Expression => return None,
    })
}

struct Html<'out, S>(&'out mut S);

impl<'s, S: Sink<Part<'s>>> Sink<markup::Fragment<'s>> for Html<'_, S> {
    const SCOPES: bool = S::SCOPES;

    fn token(&mut self, part: markup::Fragment<'s>, range: Range<usize>) {
        if !S::SCOPES {
            match part.html() {
                Some(Token::QuoteBegin | Token::QuoteEnd) => return,
                Some(Token::AttributeName) => {
                    self.0.token(Part::Html(part), range.clone());
                    return self.0.token(Part::Property, range);
                }
                _ => {}
            }
        }
        self.0.token(Part::Html(part), range);
    }

    fn open(&mut self, part: markup::Fragment<'s>, start: usize) {
        self.0.open(Part::Html(part), start);
    }

    fn close(&mut self, end: usize) {
        self.0.close(end);
    }

    fn embedded(&mut self, language: &'static str, range: Range<usize>) {
        self.0.embedded(language, range);
    }
}

fn scan<'s>(_: AngularHtml, source: &'s str, sink: &mut impl Sink<Part<'s>>) {
    let mut flow = flow::Blocks::default();
    // A value can contain many {{ ... }} expressions. Find its boundary at
    // most once, so an unfinished expression stays inside its value.
    let mut value_end = 0;
    markup::scan(
        source,
        &mut Html(sink),
        std::convert::identity,
        b"{@}",
        |at, place, Html(sink)| match place {
            Place::Tag { name, .. } if name.contains('-') => {
                sink.token(Part::Component, at..at + name.len());
                Some(at + name.len())
            }
            Place::Attribute { .. } => binding::attribute(source, at, *sink),
            Place::Text | Place::Value { .. } if source[at..].starts_with("{{") => {
                let limit = if let Place::Value { quote, .. } = place {
                    if at >= value_end {
                        value_end = binding::value_end(source.as_bytes(), at, quote);
                    }
                    value_end
                } else {
                    source.len()
                };
                Some(interpolate(&source[..limit], at, *sink))
            }
            Place::Text => flow.consume(source, at, *sink),
            _ => None,
        },
    );
    flow.finish(sink, source.len());
}

fn interpolate<'s>(source: &'s str, at: usize, sink: &mut impl Sink<Part<'s>>) -> usize {
    let start = at + 2;
    let stop = expression::end(source, start, b"}}");
    let end = if source[stop..].starts_with("}}") {
        stop + 2
    } else {
        stop
    };
    sink.token(Part::Interpolation, at..end);
    sink.token(Part::Brace, at..start);
    expression(source, start..stop, Context::Binding, sink);
    sink.token(Part::Brace, stop..end);
    end
}

fn spaces(bytes: &[u8], mut at: usize) -> usize {
    while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
        at += 1;
    }
    at
}
