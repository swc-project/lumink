//! Svelte and Astro share the HTML tokenizer. The template layer handles
//! expressions at boundaries supplied by HTML, including attribute values.

mod directives;
mod scan;
mod script;
mod vscode;

use crate::{
    html::Token,
    markup::{Fragment, Kind, NAMES},
    projection::Scopes,
};
use scan::scan;
use vscode::{root, vscode};

crate::languages! {
    @host
    /// Component templates with JavaScript or TypeScript expressions.
    ///
    /// Script and style bodies follow HTML boundaries. Component names, template
    /// directives and interpolation depend on the selected dialect.
    enum Component {
        /// Svelte components, including blocks, snippets and element directives.
        svelte::Svelte,
        /// Astro components, including frontmatter, fragments and raw markup.
        astro::Astro,
    }
}

#[derive(Clone, Copy)]
enum Argument {
    This,
    Name,
    Class,
    Style,
    Action,
    Parameter,
}

#[derive(Clone, Copy)]
enum Part<'s> {
    Html(Token<'s>),
    Jsx(Token<'s>),
    JsxElement { bare: bool },
    JsxChildren,
    JsxName(bool),
    JsxBegin,
    JsxEnd,
    Inline(Fragment<'s>),
    Nested,
    Markup(Fragment<'s>),
    Text,
    Body(&'s str, Option<&'s str>),
    SectionAttributes(&'s str, &'s str),
    Dollar,
    TagName,
    ComponentType,
    ComponentName,
    ComponentDot,
    CustomElement,
    Element,
    Builtin,
    Fragment(bool),
    TagBegin,
    TagEnd,
    Frontmatter,
    Fence,
    Raw,
    TemplateLiteral,
    TemplateHole,
    TemplateBody,
    TemplateOpen,
    TemplateClose,
    Unquoted,
    AttachMark,
    AttachKeyword,
    AttachPrefix,
    Attribute,
    Property,
    Directive(&'s str),
    Argument(Argument),
    Modifier,
    Pipe,
    Colon,
    Expression,
    Begin,
    End,
    Block(&'s str, u8),
    Open,
    Close,
    Marker,
    Keyword(&'s str),
    Binding(&'s str),
    Snippet,
    Constant,
    Comma,
    KeyParen,
}

// Zed extensions svelte 0.2.11 and astro 0.2.2, languages/*/highlights.scm.
// The tag name and the component role deliberately occupy the same range.
fn zed(lang: Component, part: Part<'_>) -> Option<Kind> {
    use Part::*;
    let svelte = lang == Component::Svelte;
    Some(match part {
        Markup(f) | Inline(f) => return f.zed(),
        Html(token) | Jsx(token) => match token {
            Token::TagBegin | Token::TagEnd if svelte => Kind::TagBracket,
            Token::TagBegin | Token::TagEnd => Kind::TagDelimiter,
            Token::Equals => Kind::Operator,
            Token::Quoted(0) => return None,
            Token::Quoted(_) => Kind::String,
            Token::Value if !svelte => Kind::String,
            Token::Value | Token::QuoteBegin | Token::QuoteEnd | Token::Entity(..) => return None,
            _ => return token.zed(),
        },
        TagBegin | TagEnd => Kind::TagDelimiter,
        TagName => Kind::Tag,
        ComponentType if svelte => Kind::ComponentConstructor,
        ComponentType => Kind::TagComponent,
        Property => Kind::TagProperty,
        Directive(_) => Kind::AttributeFunction,
        Argument(..) => Kind::Attribute,
        Colon | Marker | AttachMark => Kind::TagSpecial,
        Modifier => Kind::AttributeSpecial,
        Pipe => Kind::Delimiter,
        Keyword(_) | AttachKeyword => Kind::Keyword,
        Binding("as") => Kind::TagKeyword,
        Binding(_) => Kind::Keyword,
        JsxBegin | JsxEnd | Begin | End | Open | Close | Attribute => Kind::Bracket,
        Snippet => Kind::Function,
        Constant => Kind::Variable,
        Comma => Kind::Delimiter,
        KeyParen => Kind::Bracket,
        TemplateLiteral => Kind::String,
        TemplateOpen | TemplateClose => Kind::Special,
        Unquoted if !svelte => Kind::String,
        _ => return None,
    })
}
