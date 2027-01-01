//! HTML templates with brace-delimited expressions, statements and comments.
//! The HTML host retains its state while the dialect consumes a whole template expression.

mod scan;
mod vscode;
mod zed;

use crate::markup::{self, Kind, NAMES};
use crate::projection::{Scopes, Sink};
use scan::scan;
use vscode::{root, vscode};
use zed::zed;

crate::languages! {
    @host
    /// Jinja-style templates over HTML. Tags and filters are classified lexically.
    /// These adapters use default delimiters and do not evaluate the template or
    /// resolve user-defined filters, macros or language extensions.
    enum JinjaFamily {
        /// Jinja and Jinja2 HTML templates.
        jinja::Jinja,
        /// Twig templates, including interpolation inside double-quoted strings.
        twig::Twig,
        /// Nunjucks, including regular expression literals and async loops.
        nunjucks::Nunjucks,
        /// Django templates, including named verbatim blocks and filter arguments.
        django::Django,
    }
}

use JinjaFamily::*;

#[derive(Clone, Copy, PartialEq)]
enum Section {
    Value,
    Statement,
    Custom,
    Comment,
    Raw,
}

#[derive(Clone, Copy, PartialEq)]
enum Group {
    List,
    Index,
    Map,
    Parens,
    Arguments,
    Parameters,
    Interpolation,
}

#[derive(Clone, Copy, PartialEq)]
enum Name {
    Variable,
    Member,
    Call,
    Filter,
    Test,
    Block,
    Macro,
    Parameter,
    Key,
    Boolean,
    Null,
    Logical,
    Comparison,
    Bitwise,
    ForIn,
    Keyword,
    Import,
    Attribute,
    Library,
    Argument,
}

#[derive(Clone, Copy)]
enum Part<'s> {
    Html(markup::Fragment<'s>),
    Section(Section),
    Marker(Section, bool),
    TrimmedMarker,
    SplitMarker(Section, bool),
    Trim,
    BlockComment,
    CommentText,
    Spell,
    RawText,
    Tag(&'s str),
    Label,
    Name(Name, &'s str),
    Path(Name),
    Segment(Name),
    Pipe,
    Filter,
    Number(bool),
    String(u8),
    TemplateName,
    ArgumentString(u8),
    QuotedArgument,
    InlineComment,
    Regex,
    Quote(bool),
    Escape(&'s str),
    Group(Group),
    Inside(Group),
    Bracket(Group, bool),
    Dot,
    PathDot,
    Comma,
    Colon,
    Assign,
    Operator(&'s str),
}
