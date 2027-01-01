//! Razor alternates between markup, directives and slices of C#. Keep the
//! boundary scan here, so even markup nested in a statement uses the same
//! tag and expression rules as the top-level document.

mod directive;
mod embedded;
mod expression;
mod markup;
mod vscode;

use std::{collections::VecDeque, ops::Range};

use crate::projection::{Scopes, Sink};
use crate::{csharp, stylesheet};
use markup::Markup;
use vscode::vscode;

crate::languages! {
    /// Razor components (`.razor`) and MVC views (`.cshtml`).
    ///
    /// The scanner tracks Razor transitions in markup and attribute values.
    /// Script and style bodies keep their enclosing scopes. User-defined
    /// attribute names share the unrecognized-attribute scope prefix.
    struct Razor => "razor";
}

#[derive(Clone, Copy, PartialEq)]
enum Block {
    Code,
    Directive,
    Section,
    Statement,
    Switch,
}

#[derive(Clone, Copy)]
enum Part<'src> {
    CSharp(csharp::Fragment),
    Script(crate::markup::Fragment<'src>),
    Css(stylesheet::CssFragment<'src>),
    Comment,
    CommentStar,
    CommentText,
    Escape,
    CommentMark,
    ExpressionMark,
    BlockMark,
    DirectiveMark(&'src str),
    Keyword(&'src str),
    Directive,
    Section,
    SectionName,
    Namespace,
    TypeName,
    Type,
    Alias,
    Property,
    RenderMode,
    Static,
    Dot,
    Delimiter,
    TypeBegin,
    TypeEnd,
    Semicolon,
    Assign,
    TagHelper,
    Wildcard,
    Comma,
    PrefixColon,
    HelperName,
    Statement(&'src str),
    Continuation(&'src str),
    Exception,
    Block(Block),
    Open(Block),
    Close(Block),
    Explicit,
    Implicit,
    Arguments(u8),
    Await,
    AwaitPrefix,
    Coroutine,
    ParenOpen(bool),
    ParenClose(bool),
    Code,
    Line,
    TextTag(bool),
    EmbeddedHtml,
    RawText(&'src str),
    Tag(&'src str, bool),
    TagBegin,
    TagEnd,
    TagName,
    Doctype,
    DoctypeName,
    DoctypeValue,
    HtmlComment,
    HtmlCommentMark,
    Attribute(&'src str),
    AttributeName(bool),
    Equals,
    Quoted(u8),
    QuoteBegin,
    QuoteEnd,
    Value,
    Entity(&'src str),
    EntityMark,
}

crate::captures! {
    ScriptMethod => "function.method",
    ScriptControl => "keyword.control",
    ScriptDeclaration => "keyword.declaration",
    ScriptVariable => "variable.special",
    Regex => "string.regex",
    KeywordOperator => "keyword.operator",
    Import => "keyword.import",
    ImportControl => "keyword.control.import",
    CssConditional => "keyword.control.conditional",
    Return => "keyword.control.return",
    CssDefinition => "keyword.function",
    Class => "selector.class",
    Id => "selector.id",
    Pseudo => "selector.pseudo",
    Module => "module",
    Member => "variable.other.member",
    Boolean => "boolean",
    CssConstant => "constant",
    Unit => "type.unit",
    Label => "label",
    Embedded => "embedded",
    CssSpecial => "punctuation.special",
    Punctuation => "punctuation",
    Definition => "property.definition",
    Constructor => "constructor",
    Builtin => "type.builtin",
    Number => "number",
    Escape => "string.escape",
    Constant => "constant.builtin",
    Parameter => "variable.parameter",
    Macro => "constant.macro",
    Comment => "comment",
    Keyword => "keyword",
    Conditional => "keyword.conditional",
    Repeat => "keyword.repeat",
    Exception => "keyword.exception",
    Coroutine => "keyword.coroutine",
    Bracket => "punctuation.bracket",
    Delimiter => "punctuation.delimiter",
    Variable => "variable",
    Type => "type",
    Property => "property",
    Function => "function",
    BuiltinFunction => "function.builtin",
    Operator => "operator",
    Special => "character.special",
    Tag => "tag",
    Doctype => "tag.doctype",
    Attribute => "attribute",
    String => "string",
    Entity => "string.special",
    HtmlBracket => "punctuation.bracket.html",
    HtmlDelimiter => "punctuation.delimiter.html",
}

fn root(_: Razor) -> Scopes {
    &["text.html.cshtml"]
}

// The community bozidarsk/zed-razor 0.0.1 query uses separate captures for
// the transition and keyword. Its HTML injection uses Zed's HTML query
// (extensions/html/languages/html/highlights.scm) for the markup itself.
fn zed(_: Razor, part: Part<'_>) -> Option<Kind> {
    use Part::*;
    Some(match part {
        CSharp(fragment) => return fragment.zed().map(Kind::from),
        Css(fragment) => return fragment.zed().map(Kind::from),
        Script(fragment) => return embedded::script(fragment.zed()?),
        Comment | HtmlComment => Kind::Comment,
        ExpressionMark => Kind::Variable,
        DirectiveMark(name) | Keyword(name) => match name {
            "if" | "switch" => Kind::Conditional,
            "for" | "foreach" | "while" | "do" => Kind::Repeat,
            "try" => Kind::Exception,
            "lock" | "section" => Kind::Keyword,
            _ => Kind::Macro,
        },
        BlockMark | Escape | Line => Kind::Macro,
        Await | Continuation(_) => Kind::Keyword,
        Coroutine => Kind::Coroutine,
        Exception => Kind::Exception,
        Open(_) | Close(_) | ParenOpen(_) | ParenClose(_) => Kind::Bracket,
        SectionName | Namespace | TypeName | Property | HelperName | Alias => Kind::Variable,
        Type => Kind::Type,
        Static => Kind::Keyword,
        RenderMode => Kind::Property,
        Dot | Delimiter | Semicolon | Comma => Kind::Delimiter,
        TypeBegin | TypeEnd | Assign | PrefixColon => Kind::Operator,
        Wildcard => Kind::Special,
        Doctype => Kind::Doctype,
        TagName => Kind::Tag,
        TagBegin | TagEnd => Kind::HtmlBracket,
        AttributeName(true) => Kind::Function,
        AttributeName(false) => Kind::Attribute,
        Equals => Kind::HtmlDelimiter,
        QuoteBegin | QuoteEnd | Value => Kind::String,
        Entity(_) => Kind::Entity,
        _ => return None,
    })
}

struct Scanner<'src, 'sink, S> {
    source: &'src str,
    bytes: &'src [u8],
    sink: &'sink mut S,
    arguments: VecDeque<Range<usize>>,
}

// Bound only the alternation between Razor and markup. HTML elements and
// C# delimiters are counted iteratively, even on incomplete documents.
const MAX_DEPTH: usize = 48;

fn scan<'src>(_: Razor, source: &'src str, sink: &mut impl Sink<Part<'src>>) {
    let mut scanner = Scanner {
        source,
        bytes: source.as_bytes(),
        sink,
        arguments: VecDeque::new(),
    };
    scanner.markup(0, Markup::Document, 0);
}

impl<'src, S: Sink<Part<'src>>> Scanner<'src, '_, S> {
    fn spaces(&self, mut at: usize) -> usize {
        while self.bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
        at
    }

    fn code(&mut self, range: Range<usize>) {
        self.fragment(range, false);
    }

    fn fragment(&mut self, range: Range<usize>, members: bool) {
        if !range.is_empty() {
            csharp::Fragment::scan(self.source, range, self, members, std::convert::identity);
        }
    }
}
