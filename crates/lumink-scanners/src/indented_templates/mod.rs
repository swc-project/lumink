//! Indentation-sensitive Ruby templates. Tags keep the ordinary line scanner
//! active for children. Only comments, filters and verbatim text claim an
//! indented body, so ordinary nesting needs no stack.

mod attributes;
mod scan;
mod text;
mod vscode;

use crate::markup::{self, Kind, NAMES};
use crate::ruby_expr;
use scan::scan;
use vscode::{root, vscode};

crate::languages! {
    /// Ruby templates that use indentation and shorthand CSS selectors.
    ///
    /// The scanners recognize literal and interpolated text, attributes and
    /// embedded Ruby expressions. They don't execute helpers or custom filters.
    enum IndentedTemplate {
        /// Percent-prefixed tags, Ruby hashes, object references and filters.
        haml::Haml,
        /// Bare tag names, inline tag expansion and optional attribute wrappers.
        slim::Slim,
    }
}

use IndentedTemplate::{Haml, Slim};

#[derive(Clone, Copy)]
enum Part<'s> {
    Doctype,
    Prolog,
    Comment { html: bool },
    CommentText,
    CommentHeader,
    CommentMark,
    Filter(&'s str),
    FilterHeader(&'s str),
    FilterName(&'s str),
    FilterColon,
    TagLine,
    Tag,
    Percent,
    TagName,
    Class,
    Id,
    SelectorMark(u8),
    SelectorName(u8),
    Expand,
    Whitespace,
    Space,
    Slash,
    Continuation,
    List(u8),
    Open(u8),
    Close(u8),
    Attribute,
    Name,
    Assign,
    AttributeConstant(ruby_expr::Fragment),
    Value { wrapped: bool },
    Splat,
    SplatMark,
    Quoted(u8),
    QuoteStart,
    QuoteEnd,
    Text,
    Verbatim,
    VerbatimMark,
    VerbatimBody,
    Escaped,
    Interpolation,
    InterpolationStart,
    InterpolationEnd,
    Brace,
    RubyLine,
    CodeMark,
    CodeOperator,
    Code,
    Reference(ruby_expr::Fragment),
    Ruby(ruby_expr::Fragment),
    Markup(markup::Fragment<'s>),
}

// davidcornu/zed-haml 0.4.1 and calmyournerves/zed-slim 1.0.1,
// languages/{haml,slim}/highlights.scm and injections.scm.
fn zed(language: IndentedTemplate, part: Part<'_>) -> Option<Kind> {
    use Part::*;
    Some(match (language, part) {
        // Object references and unquoted Haml values use the host's query
        // for simple variables, unlike the Ruby injected in a hash or line.
        (_, Reference(token)) => match token {
            ruby_expr::Fragment::Instance
            | ruby_expr::Fragment::ClassVariable
            | ruby_expr::Fragment::Global
            | ruby_expr::Fragment::GlobalSpecial => Kind::SpecialVariable,
            ruby_expr::Fragment::Constant => Kind::Constant,
            _ => return token.zed(),
        },
        (_, Ruby(token) | AttributeConstant(token)) => return token.zed(),
        (_, Markup(token)) => return token.zed(),
        (Haml, Doctype) => Kind::Doctype,
        (Slim, Doctype) | (_, CodeOperator) => Kind::Keyword,
        (_, CommentText) => Kind::Comment,
        (Haml, Tag) => Kind::Tag,
        (Slim, Tag) => Kind::Type,
        (Haml, Class | Id) => Kind::Property,
        (Slim, Class) | (Haml, FilterName(_)) => Kind::Function,
        (Slim, Id) => Kind::Constant,
        (Slim, FilterName(_)) => Kind::Builtin,
        (_, FilterColon | Assign | Expand) => Kind::Delimiter,
        (_, Name) => Kind::Attribute,
        (_, Quoted(_) | Text | Verbatim) => Kind::String,
        (_, Escaped) => Kind::Escape,
        (_, Interpolation) => Kind::Embedded,
        (_, Open(_) | Close(_)) | (Haml, Brace) => Kind::Bracket,
        (Haml, Whitespace | Slash | Continuation) => Kind::Special,
        _ => return None,
    })
}
