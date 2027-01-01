//! Vue and WXML share HTML structure and brace interpolation. In Vue a
//! directive owns its expression, while in WXML an ordinary attribute may
//! contain a sequence of literal strings and JavaScript interpolations.

mod scan;
mod vscode;

use crate::{
    html::Token,
    markup::{self, Kind, NAMES},
    projection::Scopes,
};
use scan::scan;
use vscode::vscode;

crate::languages! {
    @host
    /// Bindings in HTML-based templates, without evaluating the expressions.
    enum BindingTemplate {
        /// Vue single-file components and template fragments. User-defined
        /// component names use the static prefix of Volar's dynamic tag scopes.
        vue::Vue,
        /// WeChat Mini Program templates, including event bindings and WXS blocks.
        wxml::Wxml,
    }
}

use BindingTemplate::{Vue, Wxml};

fn root(language: BindingTemplate) -> Scopes {
    match language {
        Vue => &["text.html.vue"],
        Wxml => &["text.html.wxml"],
    }
}

fn component(name: &str) -> bool {
    name.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
}

#[derive(Clone, Copy)]
enum Part<'s> {
    Html(markup::Fragment<'s>),
    TemplateBody,
    SectionAttributes,
    TagEdge(bool),
    TagName(&'s str),
    Component,
    Directive(&'s str),
    DirectiveName(&'s str),
    Shorthand(u8),
    Colon,
    Argument,
    ArgumentEdge,
    ModifierDot,
    Modifier,
    Equals,
    Binding,
    Quote(bool),
    Expression,
    Interpolation,
    InterpolationEdge(bool),
    InterpolationBody,
    WxKeyword,
    WxDirective,
    WxSpecial,
    WxText,
    Wxs,
    WxId,
    WxIdText,
    WxEvent,
    WxHandler,
    WxHandlerText,
}

// Zed vue 0.4.1 (ab1497fe) and BlockLune/zed-wxml 0.1.0 (6e5ec708).
// Vue captures an entire tag and each directive before the nested roles.
// WXML instead captures both an attribute name and its special meaning.
fn zed(language: BindingTemplate, part: Part<'_>) -> Option<Kind> {
    use Part::*;
    Some(match part {
        Html(fragment) if fragment.is_body() => Kind::Embedded,
        Html(fragment) => match fragment.html() {
            Some(Token::Tag(_, _)) if language == Vue => Kind::Tag,
            Some(Token::Tag("import" | "include", false)) => Kind::Keyword,
            Some(Token::TagBegin | Token::TagEnd) => Kind::Bracket,
            Some(Token::Attribute(_)) if language == Vue => Kind::Attribute,
            Some(Token::AttributeName) if language == Vue => return None,
            Some(Token::AttributeName) => Kind::Property,
            Some(Token::Equals) if language == Wxml => Kind::Operator,
            Some(Token::Equals) => Kind::Delimiter,
            Some(Token::Quoted(0)) if language == Vue => return None,
            Some(Token::Quoted(_)) => Kind::String,
            Some(Token::QuoteBegin | Token::QuoteEnd) if language == Wxml => Kind::Delimiter,
            Some(Token::QuoteBegin | Token::QuoteEnd | Token::Value) => return None,
            Some(Token::Entity(..)) if language == Wxml => Kind::Escape,
            _ => return fragment.zed(),
        },
        TagEdge(_) => Kind::Bracket,
        TagName(_) => Kind::Tag,
        Component => Kind::ComponentConstructor,
        Directive(_) => Kind::Property,
        DirectiveName(_) => Kind::Directive,
        Equals if language == Wxml => Kind::Operator,
        Shorthand(_) | Colon | Equals => Kind::Delimiter,
        Argument => Kind::Attribute,
        WxId => Kind::Property,
        Binding | WxHandler => Kind::String,
        Interpolation => Kind::Special,
        InterpolationBody | Wxs => Kind::Embedded,
        WxKeyword => Kind::Keyword,
        WxDirective => Kind::Strong,
        WxSpecial => Kind::PropertySpecial,
        WxText => Kind::TextLiteral,
        Quote(_) if language == Wxml => Kind::Delimiter,
        TemplateBody | SectionAttributes | ArgumentEdge | ModifierDot | Modifier | Quote(_)
        | Expression | InterpolationEdge(_) | WxEvent | WxHandlerText | WxIdText => return None,
    })
}
