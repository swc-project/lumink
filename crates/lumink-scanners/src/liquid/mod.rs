//! Liquid has two expression delimiters and a line-oriented form of its tags.
//! Only Liquid consumes the contents of a raw, comment, doc or code block.

mod blocks;
mod scan;
mod vscode;

use crate::markup::{self, Kind, NAMES};
use crate::projection::Scopes;
use scan::scan;
use vscode::vscode;

crate::languages! {
    @host
    /// Shopify Liquid in HTML, including the multiline `liquid` tag and filters.
    struct Liquid => "liquid";
}

fn root(_: Liquid) -> Scopes {
    &["text.html.liquid"]
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    Raw,
    Doc,
    Style,
    Script,
    Schema,
}

#[derive(Clone, Copy)]
enum Part<'s> {
    Html(markup::Fragment<'s>),
    Object,
    Tag,
    Begin,
    BareMarker,
    End,
    Statement(&'s str),
    TagName(&'s str),
    Comment,
    InlineComment,
    CommentText,
    Section(Block),
    BlockTag(Block, bool),
    BlockName(Block),
    Body(Block),
    Annotation,
    DocType,
    DocParam,
    DocDescription,
    Example,
    Group(u8),
    Bracket(u8),
    Range,
    Lookup,
    Comma,
    String(u8),
    Number,
    Boolean,
    Constant,
    Identifier,
    Variable(&'s str),
    Member,
    Parameter(&'s str),
    Filter,
    Call,
    Key,
    NamedArgument,
    Modifier,
    Reversed,
    Colon,
    Pipe,
    Operator,
    Compare,
    Logical,
    In,
    With,
    By,
    For,
}

// TheBeyondGroup/zed-shopify-liquid 0.7.0, languages/liquid/highlights.scm.
// A filter name and a named argument also match the general identifier query.
fn zed(_: Liquid, part: Part<'_>) -> Option<Kind> {
    use Part::*;
    Some(match part {
        Html(f) => return f.zed(),
        Begin | End | BareMarker => Kind::Special,
        Comment | InlineComment | Section(Block::Doc) | Body(Block::Doc) => Kind::Comment,
        Body(Block::Raw) => Kind::Spell,
        TagName(
            "if" | "elsif" | "else" | "endif" | "unless" | "endunless" | "case" | "when"
            | "endcase",
        ) => Kind::Conditional,
        TagName(
            "for" | "endfor" | "tablerow" | "endtablerow" | "paginate" | "endpaginate" | "cycle"
            | "break" | "continue",
        )
        | By
        | For => Kind::Repeat,
        TagName("render" | "include" | "include_relative" | "section" | "sections") => Kind::Import,
        TagName(_) | BlockName(_) | With | Annotation => Kind::Keyword,
        DocType => Kind::Type,
        Example => Kind::Embedded,
        Logical | In => Kind::KeywordOperator,
        Member | Variable(_) | Parameter(_) | Reversed | Constant | Identifier | DocParam => {
            Kind::Variable
        }
        Call => Kind::Call,
        Key => Kind::Parameter,
        Boolean => Kind::Boolean,
        Number => Kind::Number,
        String(_) => Kind::String,
        Colon | Pipe | Compare | Operator => Kind::Operator,
        Bracket(_) => Kind::Bracket,
        Comma | Lookup => Kind::Delimiter,
        Filter | NamedArgument | Modifier | Object | Tag | Statement(_) | Section(_)
        | BlockTag(..) | Body(_) | CommentText | DocDescription | Group(_) | Range => return None,
    })
}
