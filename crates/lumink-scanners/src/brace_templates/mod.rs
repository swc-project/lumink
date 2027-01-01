//! Brace templates share the HTML host, expression boundaries and path roles.
//! Handlebars parses helper calls. Mustache keeps section and delimiter state
//! across successive visits from the host, including inside attribute values.

mod expression;
mod sections;
mod vscode;

use crate::{
    html::Token,
    markup::{self, Kind, NAMES},
    projection::{Scopes, Sink},
};
use vscode::vscode;

crate::languages! {
    @host
    /// HTML templates with Handlebars helpers or Mustache sections.
    ///
    /// The adapters highlight the source without expanding partials or running
    /// helpers. Mustache delimiter changes are local to a single document.
    enum BraceTemplate {
        /// Handlebars, including Glimmer-style component tags and block parameters.
        handlebars::Handlebars,
        /// Mustache, including inverted sections and custom delimiters.
        mustache::Mustache,
    }
}

fn root(lang: BraceTemplate) -> Scopes {
    match lang {
        BraceTemplate::Handlebars => &["text.html.handlebars"],
        BraceTemplate::Mustache => &["source.mustache"],
    }
}

fn scan<'s>(lang: BraceTemplate, source: &'s str, sink: &mut impl Sink<Part<'s>>) {
    match lang {
        BraceTemplate::Handlebars => expression::scan(source, sink),
        BraceTemplate::Mustache => sections::scan(source, sink),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Tag {
    Inline,
    Start,
    End,
    Else,
    Partial,
    PartialBlock,
    Sigiled,
    Raw,
    Layout,
    SetDelimiters,
}

#[derive(Clone, Copy)]
enum Argument {
    Name,
    Control,
    Value,
    Key,
    Binding,
    Layout,
}

#[derive(Clone, Copy)]
enum Part<'s> {
    Html(markup::Fragment<'s>),
    Element(&'s str),
    AttributeKey(bool),
    AttributeName(bool),
    Statement(Tag),
    Comment,
    Annotation,
    SectionText,
    SectionName,
    EscapedOpener,
    LiteralBody,
    Brace,
    CompoundBrace,
    BracePrefix,
    LayoutBrace,
    Sigil,
    Control,
    Condition,
    Argument(Argument),
    Paren,
    Dot,
    Variable,
    Current,
    Property,
    Constructor,
    Function,
    Keyword,
    Boolean,
    Constant,
    Number,
    Equals,
    Pipe,
    Quoted(u8),
    QuoteBegin,
    QuoteEnd,
    Escape,
}

fn spaces(bytes: &[u8], mut at: usize) -> usize {
    while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
        at += 1;
    }
    at
}

// Zed Ember 0.1.0 languages/glimmer/highlights.scm (8d19d957) and
// Zed Mustache 0.0.1 languages/mustache/highlights.scm (60cb9c43).
fn zed(lang: BraceTemplate, part: Part<'_>) -> Option<Kind> {
    let mustache = lang == BraceTemplate::Mustache;
    Some(match part {
        Part::Html(fragment) if !mustache => match fragment.html() {
            Some(Token::TagBegin | Token::TagEnd) => Kind::Bracket,
            Some(Token::Equals) => Kind::Operator,
            Some(Token::Quoted(b'\'' | b'"')) => Kind::String,
            Some(Token::Value | Token::QuoteBegin | Token::QuoteEnd) => return None,
            _ => return fragment.zed(),
        },
        Part::Html(fragment) => return fragment.zed(),
        Part::Element(name) if name.as_bytes()[0].is_ascii_uppercase() => Kind::Constructor,
        Part::Element(_) | Part::SectionName => Kind::Tag,
        Part::Statement(Tag::Partial) if mustache => Kind::Constant,
        Part::Comment => Kind::Comment,
        Part::Escape | Part::EscapedOpener => Kind::Escape,
        Part::Brace if mustache => Kind::Delimiter,
        Part::Brace | Part::CompoundBrace | Part::LayoutBrace | Part::Paren => Kind::Bracket,
        Part::Sigil => Kind::Special,
        Part::Dot if mustache => Kind::Special,
        Part::Dot => Kind::Delimiter,
        Part::Variable if mustache => Kind::SpecialVariable,
        Part::Variable => Kind::Variable,
        Part::Current => Kind::SpecialVariable,
        Part::Property => Kind::Property,
        Part::Constructor => Kind::Constructor,
        Part::Function => Kind::Function,
        Part::Keyword => Kind::Keyword,
        Part::Boolean => Kind::Boolean,
        Part::Constant => Kind::BuiltinConstant,
        Part::Number => Kind::Number,
        Part::Equals | Part::Pipe => Kind::Operator,
        Part::Quoted(_) | Part::LiteralBody => Kind::String,
        _ => return None,
    })
}
