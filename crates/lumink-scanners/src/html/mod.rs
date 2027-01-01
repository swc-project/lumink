//! HTML syntax shared with template hosts. Template callbacks consume a
//! complete construct while the surrounding tag or attribute stays open.

mod scan;
mod vscode;

use crate::{
    markup::{self, Kind, NAMES},
    projection::{Scopes, Sink},
};
#[cfg(feature = "components")]
pub(crate) use scan::markup;
#[cfg(feature = "handlebars")]
pub(crate) use scan::name_len;
pub(crate) use scan::{document, next_markup};

crate::languages! {
    @host
    /// HTML documents and fragments, including custom elements and raw text.
    ///
    /// Tag matching is lexical. Script and stylesheet bodies are delimited by
    /// their HTML end tags, independent of quotes in the embedded language.
    struct Html => "html";
}

fn root(_: Html) -> Scopes {
    &["text.html.basic"]
}

fn scan<'s>(_: Html, source: &'s str, sink: &mut impl Sink<markup::Fragment<'s>>) {
    markup::standalone(source, sink);
}

fn zed(_: Html, part: markup::Fragment<'_>) -> Option<Kind> {
    part.zed()
}

fn vscode(_: Html, part: markup::Fragment<'_>) -> Scopes {
    part.vscode()
}

/// Keep markup roles available to template dialects with different queries.
#[derive(Clone, Copy)]
pub(crate) enum Token<'s> {
    Tag(&'s str, bool),
    TagBegin,
    TagName,
    TagEnd,
    Attribute(&'s str),
    AttributeName,
    Equals,
    Quoted(u8),
    QuoteBegin,
    QuoteEnd,
    Value,
    Entity(&'s str, bool),
    EntityMark,
    Comment,
    CommentMark,
    Doctype,
    DoctypeName,
    DoctypeValue,
    DoctypeString,
    Cdata,
    CdataBody,
    Embedded,
    EmbeddedLeading,
    EmbeddedTrailing,
    ScriptEnd,
    StyleEnd,
    InlineStyle,
    InlineScript,
    StyleValue,
    ScriptValue,
}

impl Token<'_> {
    // Zed HTML 0.3.2, extensions/html/languages/html/highlights.scm (21bf193c).
    // Tree-sitter keeps entities inside attributes in the attribute_value.
    pub(crate) fn zed(self) -> Option<Kind> {
        Some(match self {
            Self::TagBegin | Self::TagEnd => Kind::HtmlBracket,
            Self::TagName => Kind::Tag,
            Self::Doctype => Kind::Doctype,
            Self::AttributeName => Kind::Attribute,
            Self::Equals => Kind::HtmlDelimiter,
            Self::QuoteBegin | Self::QuoteEnd | Self::Value => Kind::String,
            Self::Entity(_, false) => Kind::SpecialString,
            Self::Comment => Kind::Comment,
            _ => return None,
        })
    }
}
