//! sveltejs/language-tools 110.3.2 and withastro/language-tools 2.15.5.
//! Keep editor-specific nesting, including the distinction between a Svelte
//! block header and an ordinary interpolation. Dynamically constructed tag
//! and attribute scopes retain a static prefix for user-defined names.

use super::{Argument as Arg, Component, Part, Scopes, Token};

pub(super) fn root(lang: Component) -> Scopes {
    match lang {
        Component::Svelte => &["source.svelte"],
        Component::Astro => &["source.astro"],
    }
}

// Both extensions use the same names with their own suffixes for markup.
macro_rules! pair {
    ($lang:expr, $($name:literal),+) => {
        match $lang {
            Component::Svelte => &[$(concat!($name, ".svelte")),+],
            Component::Astro => &[$(concat!($name, ".astro")),+],
        }
    };
}

pub(super) fn vscode(lang: Component, part: Part<'_>) -> Scopes {
    use Part::*;
    match part {
        Inline(f) if f.is_body() => &[],
        Markup(f) | Inline(f) => f.vscode(),
        Nested => &["meta.embedded.expression.tsx"],
        JsxElement { bare: true } => &["meta.tag.without-attributes.tsx"],
        JsxElement { bare: false } => &["meta.tag.tsx"],
        JsxChildren => &["meta.jsx.children.tsx"],
        Jsx(token) => match token {
            Token::TagBegin => &["punctuation.definition.tag.begin.tsx"],
            Token::TagEnd => &["punctuation.definition.tag.end.tsx"],
            Token::AttributeName => &["entity.other.attribute-name.tsx"],
            Token::Equals => &["keyword.operator.assignment.tsx"],
            Token::Quoted(b'"') => &["string.quoted.double.tsx"],
            Token::Quoted(b'\'') => &["string.quoted.single.tsx"],
            Token::QuoteBegin => &["punctuation.definition.string.begin.tsx"],
            Token::QuoteEnd => &["punctuation.definition.string.end.tsx"],
            _ => &[],
        },
        JsxName(true) => &["entity.name.tag.tsx", "support.class.component.tsx"],
        JsxName(false) => &["entity.name.tag.tsx"],
        JsxBegin => &["punctuation.section.embedded.begin.tsx"],
        JsxEnd => &["punctuation.section.embedded.end.tsx"],
        Html(token) => html(lang, token),
        Text => &["text.svelte"],
        Body(tag, language) => body(lang, tag, language),
        SectionAttributes(tag, language) => section(tag, Some(language), true),
        Dollar => &["punctuation.definition.variable.svelte"],
        TagName | ComponentType | Property => &[],
        ComponentName => pair!(lang, "support.class.component"),
        ComponentDot if lang == Component::Astro => &[],
        ComponentDot | Colon | Marker => &["punctuation.definition.keyword.svelte"],
        Element => pair!(lang, "entity.name.tag"),
        CustomElement => pair!(lang, "meta.tag.custom", "entity.name.tag"),
        Builtin => &["keyword.control.svelte"],
        Fragment(closing) => tag(lang, "", closing),
        TagBegin => &["punctuation.definition.tag.begin.astro"],
        TagEnd => &["punctuation.definition.tag.end.astro"],
        Frontmatter => &["source.ts"],
        Fence => &["comment"],
        Raw => &["meta.raw.astro", "source.unknown"],
        Unquoted => pair!(lang, "string.unquoted"),
        AttachPrefix => &["entity.other.attribute-name.svelte"],
        AttachMark | AttachKeyword => &[],
        TemplateHole => &["meta.template.expression.tsx"],
        TemplateBody => &["meta.embedded.line.tsx"],
        TemplateOpen => &["punctuation.definition.template-expression.begin.tsx"],
        TemplateClose => &["punctuation.definition.template-expression.end.tsx"],
        TemplateLiteral => &["string.template.astro"],
        Attribute if lang == Component::Astro => &[],
        Attribute => &["entity.other.attribute-name.svelte"],
        Directive(prefix) => match prefix {
            "on" | "use" | "bind" => &["keyword.control.svelte"],
            "transition" | "in" | "out" | "animate" => &["keyword.other.animation.svelte"],
            "let" => &["storage.type.svelte"],
            _ => &["entity.other.attribute-name.svelte"],
        },
        Argument(kind) => match kind {
            Arg::Name => &["entity.name.type.svelte"],
            Arg::This => &["variable.language.svelte"],
            Arg::Class => &["entity.other.attribute-name.class.svelte"],
            Arg::Style => &["support.type.property-name.svelte"],
            Arg::Action => &["variable.function.svelte"],
            Arg::Parameter => &["variable.parameter.svelte"],
        },
        Pipe | Comma => &["punctuation.separator.svelte"],
        Modifier => &["support.function.svelte"],
        Begin => pair!(lang, "punctuation.section.embedded.begin"),
        End => pair!(lang, "punctuation.section.embedded.end"),
        Expression => match lang {
            Component::Svelte => &["meta.embedded.expression.svelte", "source.ts"],
            Component::Astro => &["meta.embedded.expression.astro", "source.tsx"],
        },
        Block(name, marker) => block(name, marker),
        Open => &["punctuation.definition.block.begin.svelte"],
        Close => &["punctuation.definition.block.end.svelte"],
        Keyword("if" | "else" | "else if") => &["keyword.control.conditional.svelte"],
        Keyword("each" | "snippet" | "key") => &["keyword.control.svelte"],
        Keyword("await" | "then" | "catch") => &["keyword.control.flow.svelte"],
        Keyword("debug") => &["keyword.other.debugger.svelte"],
        Keyword("const") => &["storage.type.svelte"],
        Keyword(_) => &["keyword.other.svelte"],
        Binding("as") => &["keyword.control.as.svelte"],
        Binding(_) => &["keyword.control.flow.svelte"],
        KeyParen => &["meta.brace.round.svelte"],
        Snippet => &["entity.name.function.ts"],
        Constant => &["variable.other.constant.svelte"],
    }
}

fn block(name: &str, marker: u8) -> Scopes {
    macro_rules! blocks {
        ($($name:literal),+) => {
            match name {
                $($name if marker == b'/' => &[concat!("meta.special.",$name,".svelte"), "meta.special.end.svelte"],
                  $name => &[concat!("meta.special.",$name,".svelte"), "meta.special.start.svelte"],)+
                "else" | "else if" => &["meta.special.else.svelte"],
                "then" => &["meta.special.then.svelte"],
                "catch" => &["meta.special.catch.svelte"],
                "html" => &["meta.special.html.svelte"],
                "const" => &["meta.special.const.svelte"],
                "render" => &["meta.special.render.svelte"],
                "debug" => &["meta.special.debug.svelte"],
                _ => &[],
            }
        }
    }
    blocks!("if", "each", "await", "key", "snippet")
}

fn html(lang: Component, token: Token<'_>) -> Scopes {
    match token {
        Token::Tag(name, closing) => tag(lang, name, closing),
        Token::TagBegin => pair!(lang, "punctuation.definition.tag.begin"),
        Token::TagEnd => pair!(lang, "punctuation.definition.tag.end"),
        Token::TagName => pair!(lang, "entity.name.tag"),
        Token::Attribute(name) => attribute(lang, name),
        Token::AttributeName => pair!(lang, "entity.other.attribute-name"),
        Token::Equals => pair!(lang, "punctuation.separator.key-value"),
        Token::Quoted(0) => &[],
        Token::Quoted(_) => pair!(lang, "string.quoted"),
        Token::QuoteBegin => pair!(lang, "punctuation.definition.string.begin"),
        Token::QuoteEnd => pair!(lang, "punctuation.definition.string.end"),
        Token::Comment => pair!(lang, "comment.block"),
        Token::CommentMark => pair!(lang, "punctuation.definition.comment"),
        Token::Entity(..) | Token::EntityMark if lang == Component::Svelte => &[],
        Token::EntityMark => &["punctuation.definition.entity.astro"],
        Token::Entity(name, _) => match name {
            "amp" => &["constant.character.entity.named.amp.astro"],
            "gt" => &["constant.character.entity.named.gt.astro"],
            "lt" => &["constant.character.entity.named.lt.astro"],
            "quot" => &["constant.character.entity.named.quot.astro"],
            "apos" => &["constant.character.entity.named.apos.astro"],
            "nbsp" => &["constant.character.entity.named.nbsp.astro"],
            _ => &["constant.character.entity"],
        },
        Token::InlineScript | Token::ScriptValue if lang == Component::Astro => token.vscode(),
        Token::InlineScript
        | Token::ScriptValue
        | Token::InlineStyle
        | Token::StyleValue
        | Token::Embedded
        | Token::Value => &[],
        _ => token.vscode(),
    }
}

fn body(lang: Component, tag: &str, language: Option<&str>) -> Scopes {
    if lang == Component::Svelte {
        return section(tag, language, false);
    }
    if tag.eq_ignore_ascii_case("style") {
        &[
            "meta.scope.tag.style.astro",
            "meta.style.astro",
            "meta.embedded.block.astro",
        ]
    } else {
        &[
            "meta.scope.tag.script.astro",
            "meta.script.astro",
            "meta.embedded.block.astro",
        ]
    }
}

fn section(tag: &str, language: Option<&str>, header: bool) -> Scopes {
    macro_rules! layers {
        ($tag:literal $(, $lang:literal)?) => {
            if header {
                &[$tag, $($lang,)? "meta.tag.start.svelte"]
            } else {
                &[$tag, $($lang,)? "meta.embedded.block.svelte"]
            }
        };
    }
    let language = language.map(|lang| lang.strip_prefix("text/").unwrap_or(lang));
    if tag.eq_ignore_ascii_case("style") {
        match language {
            Some("scss") => layers!("meta.style.svelte", "meta.lang.scss.svelte"),
            Some("less") => layers!("meta.style.svelte", "meta.lang.less.svelte"),
            Some("css") => layers!("meta.style.svelte", "meta.lang.css.svelte"),
            _ => layers!("meta.style.svelte"),
        }
    } else {
        match language {
            Some("ts") => layers!("meta.script.svelte", "meta.lang.ts.svelte"),
            Some("typescript") => layers!("meta.script.svelte", "meta.lang.typescript.svelte"),
            Some("js") => layers!("meta.script.svelte", "meta.lang.js.svelte"),
            Some("javascript") => layers!("meta.script.svelte", "meta.lang.javascript.svelte"),
            _ => layers!("meta.script.svelte"),
        }
    }
}

fn tag(lang: Component, name: &str, closing: bool) -> Scopes {
    if super::scan::void(name) && !closing {
        return pair!(lang, "meta.tag.void");
    }
    macro_rules! tags {
        ($($name:literal),+ $(,)?) => {
            match (lang,name,closing) {
                (Component::Svelte, "script", true) => &["meta.script.svelte", "meta.tag.end.svelte"],
                (Component::Svelte, "script", false) => &["meta.script.svelte", "meta.tag.start.svelte"],
                (Component::Svelte, "style", true) => &["meta.style.svelte", "meta.tag.end.svelte"],
                (Component::Svelte, "style", false) => &["meta.style.svelte", "meta.tag.start.svelte"],
                (Component::Astro, "script", true) => &["meta.scope.tag.script.astro", "meta.script.astro", "meta.tag.end.astro"],
                (Component::Astro, "script", false) => &["meta.scope.tag.script.astro", "meta.script.astro", "meta.tag.start.astro"],
                (Component::Astro, "style", true) => &["meta.scope.tag.style.astro", "meta.style.astro", "meta.tag.end.astro"],
                (Component::Astro, "style", false) => &["meta.scope.tag.style.astro", "meta.style.astro", "meta.tag.start.astro"],
                $((Component::Svelte,$name,true)=> &[concat!("meta.scope.tag.", $name, ".svelte"), "meta.tag.end.svelte"],
                  (Component::Svelte,$name,false)=> &[concat!("meta.scope.tag.", $name, ".svelte"), "meta.tag.start.svelte"],
                  (Component::Astro,$name,true)=> &[concat!("meta.scope.tag.", $name, ".astro"), "meta.tag.end.astro"],
                  (Component::Astro,$name,false)=> &[concat!("meta.scope.tag.", $name, ".astro"), "meta.tag.start.astro"],)+
                (_,_,true) => pair!(lang,"meta.scope.tag","meta.tag.end"),
                (_,_,false) => pair!(lang,"meta.scope.tag","meta.tag.start"),
            }
        };
    }
    tags!(
        "",
        "html",
        "head",
        "body",
        "title",
        "header",
        "footer",
        "main",
        "section",
        "article",
        "nav",
        "aside",
        "div",
        "span",
        "p",
        "a",
        "button",
        "ul",
        "ol",
        "li",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "b",
        "i",
        "em",
        "strong",
        "small",
        "code",
        "pre",
        "details",
        "summary",
        "blockquote",
        "dl",
        "dt",
        "dd",
        "form",
        "label",
        "select",
        "option",
        "textarea",
        "table",
        "tr",
        "th",
        "td",
        "tbody",
        "thead",
        "figure",
        "figcaption",
        "canvas",
        "video",
        "audio",
        "svg",
        "path",
        "slot",
        "template",
        "Fragment",
        "svelte:head",
        "svelte:window",
        "svelte:document",
        "svelte:body",
        "svelte:element",
        "svelte:component",
        "svelte:self",
        "svelte:options",
        "svelte:fragment",
        "svelte:boundary",
    )
}

fn attribute(lang: Component, name: &str) -> Scopes {
    if lang == Component::Svelte
        && let Some((prefix, _)) = name.split_once(':')
    {
        match prefix {
            "on" => return &["meta.directive.on.svelte"],
            "bind" => return &["meta.directive.bind.svelte"],
            "use" => return &["meta.directive.use.svelte"],
            "in" => return &["meta.directive.in.svelte"],
            "out" => return &["meta.directive.out.svelte"],
            "transition" => return &["meta.directive.transition.svelte"],
            "animate" => return &["meta.directive.animate.svelte"],
            "let" => return &["meta.directive.let.svelte"],
            "class" => return &["meta.directive.class.svelte"],
            "style" => return &["meta.directive.style.svelte"],
            _ => {}
        }
    }
    macro_rules! attributes {
        ($($name:literal),+ $(,)?) => {
            match (lang,name) {
                $((Component::Svelte,$name)=> &[concat!("meta.attribute.", $name, ".svelte")],
                  (Component::Astro,$name)=> &[concat!("meta.attribute.", $name, ".astro")],)+
                _ => pair!(lang,"meta.attribute"),
            }
        };
    }
    attributes!(
        "lang",
        "src",
        "href",
        "target",
        "class",
        "id",
        "name",
        "style",
        "value",
        "type",
        "disabled",
        "selected",
        "checked",
        "title",
        "label",
        "alt",
        "required",
        "placeholder",
        "for",
        "role",
        "slot",
        "width",
        "height",
        "hidden",
        "onclick",
        "onchange",
        "onsubmit",
        "oninput",
        "action",
        "method",
        "aria-label",
        "aria-hidden",
        "data-id",
        "module",
        "context",
        "this",
        "generics",
        "client:load",
        "client:idle",
        "client:visible",
        "client:media",
        "client:only",
        "set:html",
        "set:text",
        "class:list",
        "is:raw",
        "is:global",
        "is:inline",
        "define:vars",
        "transition:animate",
        "transition:name",
        "transition:persist",
        "transition:persist-props",
        "server:defer",
    )
}
