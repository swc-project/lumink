//! karuna/haml-vscode 1.4.1 (syntaxes/haml.json) and
//! borama/vscode-ruby-slim 0.9.5 (syntaxes/slim.tmLanguage.json).

use super::{Haml, IndentedTemplate, Part, Slim};
use crate::projection::Scopes;

pub(super) fn root(language: IndentedTemplate) -> Scopes {
    match language {
        Haml => &["text.haml"],
        Slim => &["text.slim"],
    }
}

pub(super) fn vscode(language: IndentedTemplate, part: Part<'_>) -> Scopes {
    match part {
        Part::Ruby(token) | Part::Reference(token) => token.vscode(),
        Part::Markup(token) => token.vscode(),
        _ => match language {
            Haml => haml(part),
            Slim => slim(part),
        },
    }
}

fn haml(part: Part<'_>) -> Scopes {
    use Part::*;
    match part {
        Doctype => &["meta.prolog.haml"],
        Prolog => &["punctuation.definition.prolog.haml"],
        Comment { .. } => &["comment.block.haml"],
        CommentMark => &["punctuation.section.comment.haml"],
        Filter("ruby") => &["source.ruby.embedded.filter.haml"],
        Filter("javascript") => &["js.haml"],
        Filter("css") => &["meta.embedded.css"],
        Filter("markdown") => &["meta.embedded.markdown"],
        FilterHeader("css" | "markdown") => &["entity.name.tag.haml"],
        Tag => &["meta.tag.haml"],
        Percent => &["punctuation.definition.tag.haml"],
        TagName => &["entity.name.tag.haml"],
        Class => &["meta.selector.css", "entity.other.attribute-name.class"],
        Id => &["meta.selector.css", "entity.other.attribute-name.id"],
        Slash => &["punctuation.terminator.tag.haml"],
        List(b'(') => &["meta.section.attributes.plain.haml"],
        List(b'[') => &["meta.section.object.haml"],
        List(b'{') => &["meta.section.attributes.haml"],
        Name => &["constant.other.symbol.ruby"],
        Assign => &["punctuation"],
        Quoted(b'\'') => &["string.quoted.single.ruby"],
        Quoted(_) | VerbatimBody => &["string.quoted.double.ruby"],
        Interpolation => &["source.ruby.embedded.source"],
        InterpolationStart | InterpolationEnd => &["punctuation.section.embedded.ruby"],
        RubyLine => &["meta.line.ruby.haml"],
        Code => &["source.ruby.embedded.haml"],
        _ => &[],
    }
}

fn slim(part: Part<'_>) -> Scopes {
    use Part::*;
    match part {
        Doctype => &["meta.tag.sgml.doctype.slim"],
        Comment { html: true } => &["comment.block.html.slim"],
        Comment { html: false } => &["comment.block.slim"],
        CommentHeader => &["comment.line.slash.slim"],
        CommentMark => &["punctuation.definition.comment.slim"],
        Filter(name) => filter(name),
        FilterName(name) => filter_name(name),
        TagLine => &["meta.tag.slim"],
        Tag => &["entity.name.tag.slim"],
        SelectorMark(b'.') => &["punctuation.definition.attribute.class.slim"],
        SelectorMark(_) => &["punctuation.definition.attribute.id.slim"],
        SelectorName(b'.') => &["entity.other.attribute-name.class.html"],
        SelectorName(_) => &["entity.other.attribute-name.id.html"],
        Expand => &["punctuation.definition.tag.end.slim"],
        Whitespace => &["keyword.operator.whitespace.slim"],
        Space => &["text.html.embedded.whitespace.slim"],
        Slash => &["punctuation.terminator.tag.slim"],
        List(b'(') => &["meta.parens.slim"],
        List(b'[') => &["meta.brackets.slim"],
        List(b'{') => &["meta.braces.slim"],
        Open(b'(') => &["punctuation.section.parens.begin.slim"],
        Open(b'[') => &["punctuation.section.brackets.begin.slim"],
        Open(b'{') => &["punctuation.section.braces.begin.slim"],
        Close(b')') => &["punctuation.section.parens.end.slim"],
        Close(b']') => &["punctuation.section.brackets.end.slim"],
        Close(b'}') => &["punctuation.section.braces.end.slim"],
        Attribute => &["meta.attribute-with-value.slim"],
        Name => &["entity.other.attribute-name.slim"],
        Assign => &["punctuation.separator.key-value.slim"],
        AttributeConstant(_) => &["constant.language.slim"],
        Quoted(b'\'') => &["meta.string.html", "string.quoted.single.html"],
        Quoted(_) => &["meta.string.html", "string.quoted.double.html"],
        QuoteStart => &["punctuation.definition.string.begin.html"],
        QuoteEnd => &["punctuation.definition.string.end.html"],
        Value { wrapped: true } => &[
            "meta.embedded.slim",
            "meta.string.ruby",
            "source.ruby.embedded.slim",
            "entity.other.slim.ruby-attribute-value-wrapped",
        ],
        Value { wrapped: false } => &[
            "meta.embedded.slim",
            "meta.string.ruby",
            "source.ruby.embedded.slim",
            "entity.other.slim.ruby-attribute-value",
        ],
        Splat => &[
            "meta.embedded.slim",
            "source.ruby.embedded.slim",
            "entity.other.slim.splat-attribute",
        ],
        SplatMark => &["punctuation.section.embedded.begin.ruby"],
        Text => &[
            "meta.embedded.slim",
            "text.html.embedded.slim",
            "entity.other.slim.inline-text",
        ],
        VerbatimMark => &["punctuation.section.verbatim.slim"],
        VerbatimBody => &["text.html.embedded.slim"],
        Interpolation => &[
            "meta.interpolation.slim",
            "meta.string.ruby",
            "source.ruby.embedded.slim",
        ],
        InterpolationStart => &["punctuation.section.interpolation.begin.slim"],
        InterpolationEnd => &["punctuation.section.interpolation.end.slim"],
        RubyLine => &["meta.embedded.slim", "meta.line.ruby.slim"],
        CodeMark => &["punctuation.section.embedded.slim"],
        Code => &[
            "meta.embedded.slim",
            "meta.string.ruby",
            "source.ruby.embedded.slim",
            "entity.other.slim.ruby-line",
        ],
        _ => &[],
    }
}

fn filter(name: &str) -> Scopes {
    match name {
        "javascript" => &["meta.filter.slim", "source.js.embedded.slim"],
        "ruby" => &["meta.filter.slim", "source.ruby.embedded.slim"],
        "css" => &["meta.filter.slim", "source.css.embedded.slim"],
        "scss" => &["meta.filter.slim", "source.scss.embedded.slim"],
        "sass" => &["meta.filter.slim", "source.sass.embedded.slim"],
        "less" => &["meta.filter.slim", "source.less.embedded.slim"],
        "coffee" => &["meta.filter.slim", "source.coffee.embedded.slim"],
        "markdown" => &["meta.filter.slim", "text.html.markdown.embedded.slim"],
        "erb" => &["meta.filter.slim", "text.html.erb.embedded.slim"],
        _ => &["meta.filter.slim"],
    }
}

fn filter_name(name: &str) -> Scopes {
    match name {
        "javascript" => &["constant.language.name.javascript.filter.slim"],
        "ruby" => &["constant.language.name.ruby.filter.slim"],
        "css" => &["constant.language.name.css.filter.slim"],
        "scss" => &["constant.language.name.scss.filter.slim"],
        "sass" => &["constant.language.name.sass.filter.slim"],
        "less" => &["constant.language.name.less.filter.slim"],
        "coffee" => &["constant.language.name.coffee.filter.slim"],
        "markdown" => &["constant.language.name.markdown.filter.slim"],
        "erb" => &["constant.language.name.erb.filter.slim"],
        _ => &[],
    }
}
