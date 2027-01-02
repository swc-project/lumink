//! Keep the HTML scanner in charge of tag, value and raw-text boundaries.
//! A dialect gets first refusal at its markers and may consume an entire
//! expression without closing the surrounding HTML or template scopes.

mod expression;
use crate::{
    html,
    projection::{Scopes, Sink},
    stylesheet::{self, Stylesheet},
};
// Different template hosts use different entry points into the same scanner.
#[cfg(feature = "angular-html")]
pub(crate) use expression::ts_tokens;
#[cfg(feature = "vue")]
pub(crate) use expression::wxs;
#[cfg_attr(not(feature = "all"), allow(unused_imports))]
pub(crate) use expression::{
    Bindings, balanced_end, expression, quoted as quoted_end, ts_expression,
};
use std::ops::Range;

#[cfg(feature = "components")]
pub(crate) fn ts_statements<'s, P>(
    source: &'s str,
    range: Range<usize>,
    sink: &mut impl Sink<P>,
    wrap: impl Fn(Fragment<'s>) -> P,
) {
    expression::statements(expression::Syntax::Ts, source, range, sink, wrap);
}

#[cfg(any(feature = "percent", feature = "razor"))]
pub(crate) fn js_statements<'s, P>(
    source: &'s str,
    range: Range<usize>,
    sink: &mut impl Sink<P>,
    wrap: impl Fn(Fragment<'s>) -> P,
) {
    expression::statements(expression::Syntax::Js, source, range, sink, wrap);
}

crate::captures! {
    Declaration => "keyword.declaration",
    PropertyBinding => "property-binding",
    EventBinding => "event-binding",
    JsonKey => "property.json_key",
    Tag => "tag",
    Attribute => "attribute",
    Bracket => "punctuation.bracket",
    Delimiter => "punctuation.delimiter",
    Special => "punctuation.special",
    HtmlBracket => "punctuation.bracket.html",
    HtmlDelimiter => "punctuation.delimiter.html",
    Punctuation => "punctuation",
    String => "string",
    Escape => "string.escape",
    SpecialString => "string.special",
    Regex => "string.regex",
    Comment => "comment",
    Constant => "constant",
    BuiltinConstant => "constant.builtin",
    Boolean => "boolean",
    Number => "number",
    Keyword => "keyword",
    Control => "keyword.control",
    Conditional => "keyword.conditional",
    Repeat => "keyword.repeat",
    Return => "keyword.return",
    Directive => "keyword.directive",
    Import => "keyword.import",
    Function => "function",
    Method => "function.method",
    Builtin => "function.builtin",
    Macro => "function.macro",
    Operator => "operator",
    KeywordOperator => "keyword.operator",
    Variable => "variable",
    SpecialVariable => "variable.special",
    Parameter => "variable.parameter",
    BuiltinVariable => "variable.builtin",
    Property => "property",
    Type => "type",
    BuiltinType => "type.builtin",
    Constructor => "constructor",
    Module => "module",
    Embedded => "embedded",
    Label => "label",
    Doctype => "tag.doctype",
    Call => "function.call",
    Spell => "spell",
    TagDelimiter => "tag.delimiter",
    TwigConditional => "conditional",
    TwigRepeat => "repeat",
    TwigMethod => "method",
    BareParameter => "parameter",
    Float => "number.float",
    BuiltinAttribute => "attribute.builtin",
    AttributeFunction => "attribute.function",
    AttributeSpecial => "attribute.special",
    TagProperty => "tag.property",
    ComponentConstructor => "tag.component.type.constructor",
    TagComponent => "tag.component",
    TagBracket => "tag.punctuation.bracket",
    TagSpecial => "tag.punctuation.special",
    TagKeyword => "tag.keyword",
    Binding => "property.binding",
    SpecialKeyword => "keyword.special",
    Strong => "emphasis.strong",
    InstanceVariable => "variable.special.instance",
    ClassVariable => "variable.special.class",
    StringSymbol => "string.special.symbol",
    ControlConditional => "keyword.control.conditional",
    ControlRepeat => "keyword.control.repeat",
    ControlReturn => "keyword.control.return",
    Exception => "keyword.exception",
    FunctionKeyword => "keyword.function",
    MethodDefinition => "function.method.definition",
    Selector => "selector",
    Symbol => "symbol",
    Include => "include",
    MethodCall => "method.call",
    VariableMember => "variable.member",
    TagAttribute => "tag.attribute",
    TextLiteral => "text.literal",
    Markup => "markup",
    Heading => "markup.heading",
    Raw => "markup.raw",
    Link => "markup.link",
    Error => "error",
    FunctionMethodCall => "function.method.call",
    ImportControl => "keyword.control.import",
    Class => "selector.class",
    Id => "selector.id",
    Pseudo => "selector.pseudo",
    Member => "variable.other.member",
    Unit => "type.unit",
    PropertySpecial => "property.special",
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Place<'s> {
    Text,
    Tag {
        name: &'s str,
        closing: bool,
    },
    Attribute {
        tag: &'s str,
    },
    Value {
        tag: &'s str,
        name: &'s str,
        quote: Option<u8>,
    },
}

pub(crate) trait Visitor<'s>: Sink<html::Token<'s>> {
    const HTML_BOUNDARIES: bool = false;

    fn triggers(&self) -> &[u8];
    fn next_markup(&self, tail: &[u8]) -> Option<usize> {
        html::next_markup(tail, self.triggers())
    }
    fn value_triggers(&self) -> &[u8] {
        self.triggers()
    }
    fn inject(&mut self, at: usize, place: Place<'s>) -> Option<usize>;
    fn body(&mut self, tag: &'s str, lang: Option<&'s str>, range: Range<usize>);
    fn text(&mut self, _range: Range<usize>) {}
}

#[derive(Clone, Copy)]
pub(crate) struct Fragment<'s>(Role<'s>);

#[derive(Clone, Copy)]
enum Role<'s> {
    Html(html::Token<'s>),
    Sheet(stylesheet::CssFragment<'s>),
    Code(expression::Token),
    ScriptScopes(Scopes),
    Body(Body),
}

impl<'s> From<html::Token<'s>> for Fragment<'s> {
    fn from(part: html::Token<'s>) -> Self {
        Self(Role::Html(part))
    }
}

impl<'s> From<stylesheet::CssFragment<'s>> for Fragment<'s> {
    fn from(part: stylesheet::CssFragment<'s>) -> Self {
        Self(Role::Sheet(part))
    }
}

impl<'s> Fragment<'s> {
    pub(crate) fn is_body(self) -> bool {
        matches!(self.0, Role::Body(_))
    }
    pub(crate) fn html(self) -> Option<html::Token<'s>> {
        match self.0 {
            Role::Html(h) => Some(h),
            _ => None,
        }
    }
    #[inline]
    pub(crate) fn zed(self) -> Option<Kind> {
        match self.0 {
            Role::Html(h) => h.zed(),
            Role::Sheet(c) => c.zed().map(Into::into),
            Role::Code(t) => t.zed(),
            Role::Body(_) | Role::ScriptScopes(_) => None,
        }
    }
    #[inline]
    pub(crate) fn vscode(self) -> Scopes {
        match self.0 {
            Role::Html(h) => h.vscode(),
            Role::Sheet(c) => c.vscode(),
            Role::Code(t) => t.scopes(),
            Role::ScriptScopes(scopes) => scopes,
            Role::Body(b) => b.scopes(),
        }
    }
}

pub(crate) fn standalone<'s, S: Sink<Fragment<'s>>>(source: &'s str, sink: &mut S) {
    let mut host = Host::<_, _, _, true> {
        source,
        sink,
        wrap: std::convert::identity,
        triggers: &[],
        inject: |_, _, _: &mut S| None,
    };
    html::document(source, &mut host);
}

pub(crate) fn scan<'s, P, S: Sink<P>>(
    source: &'s str,
    sink: &mut S,
    wrap: impl Fn(Fragment<'s>) -> P,
    triggers: &[u8],
    inject: impl FnMut(usize, Place<'s>, &mut S) -> Option<usize>,
) {
    let mut host = Host::<_, _, _, false> {
        source,
        sink,
        wrap,
        triggers,
        inject,
    };
    html::document(source, &mut host);
}

struct Host<'s, 'out, S, W, F, const STANDALONE: bool> {
    source: &'s str,
    sink: &'out mut S,
    wrap: W,
    triggers: &'out [u8],
    inject: F,
}

impl<'s, P, S: Sink<P>, W: Fn(Fragment<'s>) -> P, F, const STANDALONE: bool> Sink<html::Token<'s>>
    for Host<'s, '_, S, W, F, STANDALONE>
{
    const SCOPES: bool = S::SCOPES;

    fn token(&mut self, part: html::Token<'s>, range: Range<usize>) {
        self.sink.token((self.wrap)(Fragment::from(part)), range);
    }
    fn open(&mut self, part: html::Token<'s>, at: usize) {
        self.sink.open((self.wrap)(Fragment::from(part)), at);
    }
    fn close(&mut self, at: usize) {
        self.sink.close(at);
    }
}

impl<
    's,
    P,
    S: Sink<P>,
    W: Fn(Fragment<'s>) -> P,
    F: FnMut(usize, Place<'s>, &mut S) -> Option<usize>,
    const STANDALONE: bool,
> Visitor<'s> for Host<'s, '_, S, W, F, STANDALONE>
{
    const HTML_BOUNDARIES: bool = STANDALONE && S::SCOPES;

    fn triggers(&self) -> &[u8] {
        self.triggers
    }
    fn inject(&mut self, at: usize, place: Place<'s>) -> Option<usize> {
        let end = (self.inject)(at, place, self.sink)?;
        debug_assert!(end > at && self.source.is_char_boundary(end));
        Some(end)
    }
    fn body(&mut self, tag: &'s str, lang: Option<&'s str>, range: Range<usize>) {
        element_body(self.source, tag, lang, range, self.sink, &self.wrap);
    }
}

#[derive(Clone, Copy)]
enum Body {
    Script(expression::Syntax),
    Style(Stylesheet),
}
impl Body {
    fn select(tag: &str, lang: Option<&str>) -> Option<Self> {
        let value = lang.unwrap_or("").split(';').next()?.trim();
        let mut scratch = [0; 48];
        let name = crate::ascii::lowercase(value, &mut scratch)?;
        if tag.eq_ignore_ascii_case("style") {
            return Some(Self::Style(match name {
                "" | "css" | "text/css" => Stylesheet::Css,
                "scss" | "text/scss" | "text/x-scss" => Stylesheet::Scss,
                "less" | "text/less" | "text/x-less" => Stylesheet::Less,
                "sass" | "text/sass" | "text/x-sass" => Stylesheet::Sass,
                "styl" | "stylus" | "text/stylus" => Stylesheet::Stylus,
                _ => return None,
            }));
        }
        use expression::Syntax::*;
        Some(Self::Script(match name {
            ""
            | "js"
            | "module"
            | "javascript"
            | "text/javascript"
            | "application/javascript"
            | "text/ecmascript"
            | "application/ecmascript" => Js,
            "ts" | "typescript" | "text/typescript" | "application/typescript" => Ts,
            "jsx" | "text/jsx" => Jsx,
            "tsx" | "text/tsx" => Tsx,
            "json"
            | "application/json"
            | "application/ld+json"
            | "importmap"
            | "speculationrules" => Json,
            _ => return None,
        }))
    }

    fn scopes(self) -> Scopes {
        use expression::Syntax::*;
        match self {
            Self::Script(Js) => &["source.js"],
            Self::Script(Ts) => &["source.ts"],
            Self::Script(Jsx) => &["source.js.jsx"],
            Self::Script(Tsx) => &["source.tsx"],
            Self::Script(Json) => &["source.json"],
            Self::Style(lang) => crate::stylesheet::root(lang),
        }
    }
}

pub(crate) fn javascript_type(mime: &str) -> bool {
    matches!(
        Body::select("script", Some(mime)),
        Some(Body::Script(expression::Syntax::Js))
    )
}

/// Offer complete script elements to an existing parser when one is
/// registered. Short bindings and generated script fragments remain local.
pub(crate) fn element_body<'s, P>(
    source: &'s str,
    tag: &str,
    lang: Option<&str>,
    range: Range<usize>,
    sink: &mut impl Sink<P>,
    wrap: impl Fn(Fragment<'s>) -> P,
) {
    let Some(body) = Body::select(tag, lang) else {
        return;
    };
    if let Body::Script(syntax) = body {
        use expression::Syntax::*;
        let id = match syntax {
            Js => "javascript",
            Ts => "typescript",
            Jsx => "javascriptreact",
            Tsx => "typescriptreact",
            Json => "json",
        };
        sink.embedded(id, range.clone());
    }
    emit_body(body, source, range, sink, wrap);
}

/// Inline fragments have no standalone input for a registered parser.
pub(crate) fn body<'s, P>(
    source: &'s str,
    tag: &str,
    lang: Option<&str>,
    range: Range<usize>,
    sink: &mut impl Sink<P>,
    wrap: impl Fn(Fragment<'s>) -> P,
) {
    let Some(body) = Body::select(tag, lang) else {
        return;
    };
    emit_body(body, source, range, sink, wrap);
}

fn emit_body<'s, P>(
    body: Body,
    source: &'s str,
    range: Range<usize>,
    sink: &mut impl Sink<P>,
    wrap: impl Fn(Fragment<'s>) -> P,
) {
    if range.is_empty() {
        return;
    }
    sink.open(wrap(Fragment(Role::Body(body))), range.start);
    let end = range.end;
    match body {
        Body::Style(lang) => stylesheet(lang, source, range, sink, wrap),
        Body::Script(
            syntax @ (expression::Syntax::Js | expression::Syntax::Ts | expression::Syntax::Tsx),
        ) => expression::statements(syntax, source, range, sink, wrap),
        Body::Script(syntax) => expression::scan(syntax, source, range, sink, wrap),
    }
    sink.close(end);
}

pub(crate) fn stylesheet<'s, P>(
    lang: Stylesheet,
    source: &'s str,
    range: Range<usize>,
    sink: &mut impl Sink<P>,
    wrap: impl Fn(Fragment<'s>) -> P,
) {
    stylesheet::fragment(lang, source, range, sink, |part| wrap(Fragment::from(part)));
}

pub(crate) fn style<'s, P>(
    source: &'s str,
    range: Range<usize>,
    sink: &mut impl Sink<P>,
    wrap: impl Fn(Fragment<'s>) -> P,
) {
    stylesheet(Stylesheet::Css, source, range, sink, wrap);
}

impl From<stylesheet::Kind> for Kind {
    fn from(value: stylesheet::Kind) -> Self {
        match value {
            stylesheet::Kind::Comment => Self::Comment,
            stylesheet::Kind::Keyword => Self::Keyword,
            stylesheet::Kind::KeywordOperator => Self::KeywordOperator,
            stylesheet::Kind::Import => Self::Import,
            stylesheet::Kind::ImportControl => Self::ImportControl,
            stylesheet::Kind::Conditional => Self::ControlConditional,
            stylesheet::Kind::Repeat => Self::Repeat,
            stylesheet::Kind::Return => Self::ControlReturn,
            stylesheet::Kind::Definition => Self::FunctionKeyword,
            stylesheet::Kind::Operator => Self::Operator,
            stylesheet::Kind::Property => Self::Property,
            stylesheet::Kind::Attribute => Self::Attribute,
            stylesheet::Kind::Tag => Self::Tag,
            stylesheet::Kind::Class => Self::Class,
            stylesheet::Kind::Id => Self::Id,
            stylesheet::Kind::Pseudo => Self::Pseudo,
            stylesheet::Kind::Function => Self::Function,
            stylesheet::Kind::BuiltinFunction => Self::Builtin,
            stylesheet::Kind::Module => Self::Module,
            stylesheet::Kind::Variable => Self::Variable,
            stylesheet::Kind::Member => Self::Member,
            stylesheet::Kind::Parameter => Self::Parameter,
            stylesheet::Kind::Number => Self::Number,
            stylesheet::Kind::Boolean => Self::Boolean,
            stylesheet::Kind::Constant => Self::Constant,
            stylesheet::Kind::Builtin => Self::BuiltinConstant,
            stylesheet::Kind::Type => Self::Type,
            stylesheet::Kind::Unit => Self::Unit,
            stylesheet::Kind::Label => Self::Label,
            stylesheet::Kind::BuiltinType => Self::BuiltinType,
            stylesheet::Kind::String => Self::String,
            stylesheet::Kind::SpecialString => Self::SpecialString,
            stylesheet::Kind::Embedded => Self::Embedded,
            stylesheet::Kind::Bracket => Self::Bracket,
            stylesheet::Kind::Delimiter => Self::Delimiter,
            stylesheet::Kind::Special => Self::Special,
            stylesheet::Kind::Punctuation => Self::Punctuation,
        }
    }
}
