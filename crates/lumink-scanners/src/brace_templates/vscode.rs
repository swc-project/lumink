//! VS Code's built-in Handlebars grammar (daaain/Handlebars 0ffd0a2d)
//! and dnwhte/vscode-mustache-syntax-highlighting 1.1.1.

use super::{Argument, BraceTemplate, Part, Tag};
use crate::{ascii, html::Token, projection::Scopes};

pub(super) fn vscode(lang: BraceTemplate, part: Part<'_>) -> Scopes {
    if lang == BraceTemplate::Mustache {
        return match part {
            Part::Html(fragment) => fragment.vscode(),
            Part::Statement(Tag::Partial | Tag::SetDelimiters) => &["keyword.operator.mustache"],
            Part::Statement(_) => &["entity.name.tag.mustache"],
            Part::Comment => &["comment.mustache"],
            Part::SectionText => &["string.unquoted.mustache"],
            _ => &[],
        };
    }
    match part {
        Part::Html(fragment) => match fragment.html() {
            Some(Token::Tag(name, _)) => element(name, false),
            Some(Token::TagBegin | Token::TagEnd) => &["punctuation.definition.tag.html"],
            Some(Token::Attribute(_) | Token::AttributeName | Token::Quoted(0)) => &[],
            Some(Token::Quoted(q)) => quoted(q),
            _ => fragment.vscode(),
        },
        Part::Element(name) => element(name, true),
        Part::AttributeKey(true) => &["meta.attribute-with-value.id.html"],
        Part::AttributeKey(false) => &["entity.other.attribute-name.html"],
        Part::AttributeName(true) => &["entity.other.attribute-name.id.html"],
        Part::AttributeName(false) => &["entity.other.attribute-name.generic.html"],
        Part::Comment => &["comment.block.handlebars"],
        Part::Annotation => &["keyword.annotation.handlebars"],
        Part::Statement(Tag::Layout) => &["meta.preprocessor.handlebars"],
        Part::Statement(Tag::Start | Tag::PartialBlock) => {
            &["meta.function.block.start.handlebars"]
        }
        Part::Statement(Tag::End) => &["meta.function.block.end.handlebars"],
        Part::Statement(Tag::Else) => &["meta.function.inline.else.handlebars"],
        Part::Statement(_) => &["meta.function.inline.other.handlebars"],
        Part::Control | Part::Argument(Argument::Control) => {
            &["support.constant.handlebars", "keyword.control"]
        }
        Part::Brace | Part::BracePrefix | Part::Condition | Part::Argument(Argument::Binding) => {
            &["support.constant.handlebars"]
        }
        Part::LayoutBrace => &["support.function.handlebars"],
        Part::Argument(Argument::Layout) => &["support.class.handlebars"],
        Part::Argument(Argument::Name) => &["variable.parameter.handlebars"],
        Part::Argument(Argument::Key) => &[
            "entity.other.attribute-name.handlebars",
            "variable.parameter.handlebars",
        ],
        Part::Argument(Argument::Value) => &[
            "entity.other.attribute-value.handlebars",
            "variable.parameter.handlebars",
        ],
        Part::Equals => &["entity.other.attribute-name.handlebars"],
        Part::Quoted(q) => quoted(q),
        Part::QuoteBegin => &["punctuation.definition.string.begin.html"],
        Part::QuoteEnd => &["punctuation.definition.string.end.html"],
        Part::Escape => &["constant.character.escape.js"],
        Part::EscapedOpener => &["constant.character.escape.handlebars"],
        _ => &[],
    }
}

fn quoted(q: u8) -> Scopes {
    if q == b'\'' {
        &["string.quoted.single.handlebars"]
    } else {
        &["string.quoted.double.handlebars"]
    }
}

// Handlebars ships a separate tag vocabulary from text.html.basic.
fn element(name: &str, inner: bool) -> Scopes {
    let mut lower = [0; 12];
    let (group, tag): (Scopes, Scopes) = match ascii::lowercase(name, &mut lower).unwrap_or(name) {
        "body" | "head" | "html" => (
            &["meta.tag.structure.any.html"],
            &["entity.name.tag.structure.any.html"],
        ),
        "address" | "blockquote" | "dd" | "div" | "header" | "section" | "footer" | "aside"
        | "nav" | "dl" | "dt" | "fieldset" | "form" | "frame" | "frameset" | "h1" | "h2" | "h3"
        | "h4" | "h5" | "h6" | "iframe" | "noframes" | "object" | "ol" | "p" | "ul" | "applet"
        | "center" | "dir" | "hr" | "menu" | "pre" => (
            &["meta.tag.block.any.html"],
            &["entity.name.tag.block.any.html"],
        ),
        "a" | "abbr" | "acronym" | "area" | "b" | "base" | "basefont" | "bdo" | "big" | "br"
        | "button" | "caption" | "cite" | "code" | "col" | "colgroup" | "del" | "dfn" | "em"
        | "font" | "i" | "img" | "input" | "ins" | "isindex" | "kbd" | "label" | "legend"
        | "li" | "link" | "map" | "meta" | "noscript" | "optgroup" | "option" | "param" | "q"
        | "s" | "samp" | "select" | "small" | "span" | "strike" | "strong" | "sub" | "sup"
        | "table" | "tbody" | "td" | "textarea" | "tfoot" | "th" | "thead" | "title" | "tr"
        | "tt" | "u" | "var" => (
            &["meta.tag.inline.any.html"],
            &["entity.name.tag.inline.any.html"],
        ),
        "script" => (
            &["source.js.embedded.html"],
            &["entity.name.tag.script.html"],
        ),
        "style" => (
            &["source.css.embedded.html"],
            &["entity.name.tag.style.html"],
        ),
        _ => (&["meta.tag.other.html"], &["entity.name.tag.other.html"]),
    };
    if inner { tag } else { group }
}
