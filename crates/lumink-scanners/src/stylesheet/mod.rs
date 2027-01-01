//! A statement scanner shared by braced and indentation-sensitive stylesheets.
//! Only the projections translate lexical roles into editor-specific names.

#[cfg(any(feature = "razor", feature = "liquid"))]
mod embedded;
mod scan;
mod vscode;
mod zed;

#[cfg(any(feature = "razor", feature = "html"))]
use crate::projection::Sink;
#[cfg(any(feature = "razor", feature = "liquid"))]
pub(crate) use embedded::{Host, embedded};
use scan::scan;
pub(crate) use vscode::root;
use vscode::vscode;
use zed::zed;

crate::languages! {
    /// CSS and preprocessor dialects. These syntax-only scanners recognize common
    /// selectors, declarations, at-rules, nested calls and interpolations. They do
    /// not evaluate expressions, expand mixins or resolve imports.
    pub(crate) enum Stylesheet {
        /// Cascading Style Sheets, including custom properties and nested selectors.
        css::Css,
        /// Brace-delimited Sass with dollar variables and interpolation.
        scss::Scss,
        /// Less with at-sign variables and interpolation.
        less::Less,
        /// Indented Sass, including the shorthand mixin syntax.
        sass::Sass,
        /// Stylus with optional colons and unprefixed variable assignments.
        stylus::Stylus,
    }
}

crate::captures! {
    Comment => "comment",
    Keyword => "keyword",
    KeywordOperator => "keyword.operator",
    Import => "keyword.import",
    ImportControl => "keyword.control.import",
    Conditional => "keyword.control.conditional",
    Repeat => "keyword.repeat",
    Return => "keyword.control.return",
    Definition => "keyword.function",
    Operator => "operator",
    Property => "property",
    Attribute => "attribute",
    Tag => "tag",
    Class => "selector.class",
    Id => "selector.id",
    Pseudo => "selector.pseudo",
    Function => "function",
    BuiltinFunction => "function.builtin",
    Module => "module",
    Variable => "variable",
    Member => "variable.other.member",
    Parameter => "variable.parameter",
    Number => "number",
    Boolean => "boolean",
    Constant => "constant",
    Builtin => "constant.builtin",
    Type => "type",
    Unit => "type.unit",
    Label => "label",
    BuiltinType => "type.builtin",
    String => "string",
    SpecialString => "string.special",
    Embedded => "embedded",
    Bracket => "punctuation.bracket",
    Delimiter => "punctuation.delimiter",
    Special => "punctuation.special",
    Punctuation => "punctuation",
}

#[cfg(feature = "html")]
pub(crate) fn fragment<'s, P>(
    lang: Stylesheet,
    source: &'s str,
    range: std::ops::Range<usize>,
    sink: &mut impl Sink<P>,
    wrap: impl Fn(CssFragment<'s>) -> P,
) {
    let mut child = sink.region(range.start, |part| wrap(CssFragment(lang, part)));
    scan(lang, &source[range], &mut child);
}

#[cfg(any(feature = "razor", feature = "html"))]
#[derive(Clone, Copy)]
pub(super) struct CssFragment<'src>(Stylesheet, Part<'src>);

#[cfg(any(feature = "razor", feature = "html"))]
impl CssFragment<'_> {
    pub(super) fn zed(self) -> Option<Kind> {
        zed(self.0, self.1)
    }

    pub(super) fn vscode(self) -> crate::projection::Scopes {
        vscode(self.0, self.1)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Entity {
    Class,
    Id,
    Pseudo,
    Element,
    Placeholder,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Function,
    Attribute,
    Media,
    Parameters,
    Map,
    Arguments,
    Expression,
    Guard,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Function<'a> {
    Variable,
    Url,
    Calc,
    Color,
    ColorMix,
    Gradient,
    Timing,
    Transform,
    Other(&'a str),
}

#[derive(Clone, Copy)]
enum Part<'a> {
    Comment { line: bool },
    CommentStart { line: bool },
    CommentEnd,
    Selector,
    Entity(Entity, &'a str),
    Marker,
    Name(Entity),
    Pseudo(Entity),
    Tag,
    Universal,
    UniversalOperator,
    Parent,
    Combinator,
    Attribute,
    AttributeOperator,
    Header(&'a str),
    Directive(&'a str),
    At,
    Feature,
    MediaType,
    Logic(&'a str),
    Control(&'a str),
    Guard,
    When,
    Comparison,
    Keyframe,
    KeyframeOffset,
    Mixin(&'a str),
    Module,
    Dot,
    Block(&'a str),
    BlockStart(&'a str),
    BlockEnd(&'a str),
    Definition,
    Declaration,
    Property(&'a str),
    CustomProperty,
    CustomReference,
    CustomVariable,
    CustomPrefix,
    CustomName,
    Binding,
    Variable,
    VariablePrefix,
    VariableName,
    Parameter,
    ParameterComma,
    MapKey,
    MapSeparator,
    Separator,
    ImplicitSeparator,
    Terminator,
    RuleEnd,
    Comma,
    ParameterSeparator,
    Operator,
    Value,
    MediaValue,
    Literal(&'a str),
    Unquoted(&'a str),
    GradientOperator,
    ColorMixIn,
    ValueSlash,
    Flag(&'a str),
    Bang,
    Integer,
    Number,
    Magnitude,
    UnitType,
    Unit(&'a str),
    Color,
    Hash,
    Hex,
    Call(Function<'a>),
    Function(Function<'a>),
    RawArgument,
    FunctionName(&'a str),
    Group(Group),
    Open(Group),
    Close(Group),
    Interpolation,
    InterpolationStart,
    InterpolationBrace,
    InterpolationEnd,
    String(u8),
    QuoteStart,
    QuoteEnd,
    Escape { hex: bool },
}
