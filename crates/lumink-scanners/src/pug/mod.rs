//! Pug and Jade. Indentation determines which lines belong to a comment,
//! filter, code or text block. Tag arguments and inline tags keep their
//! own delimiters, even when a line contains nested JavaScript.

mod project;
mod scan;

use crate::markup::{Fragment, NAMES};
use project::{root, vscode, zed};
use scan::scan;

crate::languages! {
    /// Pug templates, including the Jade file extension and legacy doctype.
    ///
    /// Includes and filters are recognized without loading or executing them.
    struct Pug => "pug";
}

#[derive(Clone, Copy)]
enum Part<'s> {
    Embedded(Fragment<'s>),
    TemplateExpr(Fragment<'s>),
    CommentBlock { buffered: bool },
    Comment,
    Doctype,
    Import,
    ImportKeyword,
    ImportTarget,
    Keyword,
    Clause(&'s str),
    FunctionMarker,
    MixinName { definition: bool },
    NamedArgument,
    Arguments,
    Parameters,
    Symbol,
    ParamBegin,
    ParamEnd,
    Control { each: bool },
    Iterator,
    Binding,
    Membership(&'s str),
    Condition,
    CaseTag,
    Filter(&'s str),
    FilterName(&'s str),
    Tag,
    ComputedTag,
    Id,
    Class,
    Attributes,
    Paren,
    Attribute,
    Value,
    Spread,
    SpreadMark,
    SpreadName,
    Delimiter,
    Code,
    Print,
    Dot,
    Raw,
    Text,
    Pipe,
    Entity,
    Html,
    Interpolation,
    Inline,
    InlineTag,
    InlineMark,
}
