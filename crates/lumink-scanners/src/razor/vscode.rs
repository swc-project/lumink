//! VS Code's built-in Razor (cshtml.tmLanguage.json) uses the HTML grammar
//! in the document and its own, simpler tag rules inside C# statements.

use super::{Block, Part, Razor, Scopes};

pub(super) fn vscode(_: Razor, part: Part<'_>) -> Scopes {
    use Part::*;
    match part {
        CSharp(fragment) => fragment.vscode(),
        Css(fragment) => fragment.vscode(),
        Script(fragment) => fragment.vscode(),
        CommentMark | ExpressionMark | BlockMark | DirectiveMark(_) => {
            &["keyword.control.cshtml.transition"]
        }
        Comment => &["meta.comment.razor"],
        CommentStar => &["keyword.control.razor.comment.star"],
        CommentText => &["comment.block.razor"],
        Escape => &["constant.character.escape.razor.transition"],
        Keyword(name) | Continuation(name) => keyword(name),
        Directive => &["meta.directive"],
        Section => &["meta.directive.block"],
        SectionName => &["variable.other.razor.directive.sectionName"],
        Namespace => &["entity.name.type.namespace.cs"],
        TypeName | RenderMode => &["entity.name.type.cs"],
        Alias => &["entity.name.type.alias.cs"],
        Property => &["entity.name.variable.property.cs"],
        Static => &["keyword.other.static.cs"],
        Dot => &["punctuation.accessor.cs"],
        TypeBegin => &["punctuation.definition.typeparameters.begin.cs"],
        TypeEnd => &["punctuation.definition.typeparameters.end.cs"],
        Semicolon => &["keyword.control.razor.optionalSemicolon"],
        Assign => &["keyword.operator.assignment.cs"],
        TagHelper => &["string.quoted.double.cs"],
        Comma => &["punctuation.separator.comma.cs"],
        Statement(name) => statement(name),
        Block(kind) => match kind {
            super::Block::Code => &["meta.structure.razor.codeblock"],
            super::Block::Directive => &["meta.structure.razor.directive.codeblock"],
            super::Block::Section => &["meta.structure.razor.directive.markblock"],
            super::Block::Statement => &["meta.structure.razor.csharp.codeblock"],
            super::Block::Switch => &["meta.structure.razor.csharp.codeblock.switch"],
        },
        Open(kind) if control(kind) => &["punctuation.curlybrace.open.cs"],
        Close(kind) if control(kind) => &["punctuation.curlybrace.close.cs"],
        Open(_) => &["keyword.control.razor.directive.codeblock.open"],
        Close(_) => &["keyword.control.razor.directive.codeblock.close"],
        Explicit => &["meta.expression.explicit.cshtml"],
        Implicit => &["meta.expression.implicit.cshtml"],
        Arguments(b'(') => &["razor.test.balanced.parenthesis"],
        Arguments(_) => &["razor.test.balanced.brackets"],
        AwaitPrefix => &["keyword.other.await.cs"],
        ParenOpen(true) | ParenClose(true) => &["keyword.control.cshtml"],
        ParenOpen(false) => &["punctuation.parenthesis.open.cs"],
        ParenClose(false) => &["punctuation.parenthesis.close.cs"],
        Code => &["source.cs"],
        Line => &["keyword.control.razor.singleLineMarkup"],
        TextTag(false) => &["keyword.control.cshtml.transition.textTag.open"],
        TextTag(true) => &["keyword.control.cshtml.transition.textTag.close"],
        EmbeddedHtml => &["meta.embedded.block.html"],
        RawText(name) if name.eq_ignore_ascii_case("style") => &["source.css"],
        RawText(_) => &["source.js"],
        Tag(name, closing) => tag(name, closing),
        TagBegin => &["punctuation.definition.tag.begin.html"],
        TagEnd => &["punctuation.definition.tag.end.html"],
        TagName | DoctypeName => &["entity.name.tag.html"],
        Doctype => &["meta.tag.metadata.doctype.html"],
        HtmlComment => &["comment.block.html"],
        HtmlCommentMark => &["punctuation.definition.comment.html"],
        Attribute(name) => attribute(name),
        AttributeName(_) | DoctypeValue => &["entity.other.attribute-name.html"],
        Equals => &["punctuation.separator.key-value.html"],
        Quoted(b'"') => &["string.quoted.double.html"],
        Quoted(b'\'') => &["string.quoted.single.html"],
        Quoted(_) => &["string.unquoted.html"],
        QuoteBegin => &["punctuation.definition.string.begin.html"],
        QuoteEnd => &["punctuation.definition.string.end.html"],
        Entity(name) => entity(name),
        EntityMark => &["punctuation.definition.entity.html"],
        _ => &[],
    }
}

fn control(kind: Block) -> bool {
    matches!(kind, Block::Statement | Block::Switch)
}

// TextMate substitutes matched names into scope strings. Keep the known
// paths static and fall back to the closest common scope for user names.
macro_rules! names {
    ($name:expr, $default:expr, $($prefix:literal [$($word:literal),+ $(,)?]),+ $(,)?) => {
        match $name {
            $($($word => &[concat!($prefix, $word, ".html")],)+)+
            _ => $default,
        }
    };
}

fn attribute(name: &str) -> Scopes {
    names!(name, &["meta.attribute.unrecognized"],
        "meta.attribute." [
            "accept", "action", "alt", "async", "autocomplete", "autofocus", "charset",
            "checked", "class", "cols", "colspan", "content", "contenteditable", "controls",
            "data", "datetime", "defer", "disabled", "download", "enctype", "for", "form",
            "height", "hidden", "href", "id", "label", "lang", "list", "max", "maxlength",
            "media", "method", "min", "minlength", "multiple", "name", "novalidate", "open",
            "pattern", "placeholder", "readonly", "rel", "required", "rows", "rowspan",
            "selected", "size", "src", "srcset", "step", "style", "tabindex", "target",
            "title", "type", "value", "width"
        ],
        "meta.attribute.unrecognized." [
            "@attributes", "@bind", "@bind-value", "@bind-Value", "@bind:event",
            "@bind:after", "@key", "@onclick", "@onchange", "@oninput", "@onsubmit",
            "@onkeydown", "@onkeyup", "@ref", "@rendermode", "asp-action", "asp-area",
            "asp-controller", "asp-for", "asp-items", "asp-page", "asp-route-id",
            "asp-validation-for", "asp-validation-summary", "aria-label", "aria-hidden",
            "role", "Value", "Model", "OnClick", "OnValidSubmit", "Context"
        ],
        "meta.attribute.data-x." ["data-id", "data-name", "data-value", "data-x"]
    )
}

fn entity(name: &str) -> Scopes {
    if name.starts_with("#x") || name.starts_with("#X") {
        return &["constant.character.entity.numeric.hexadecimal.html"];
    }
    if name.starts_with('#') {
        return &["constant.character.entity.numeric.decimal.html"];
    }
    names!(name, &["constant.character.entity.named"],
        "constant.character.entity.named." ["amp", "lt", "gt", "quot", "apos", "nbsp", "copy", "reg"]
    )
}

fn tag(name: &str, closing: bool) -> Scopes {
    let mut buffer = [0; 12];
    let name = super::markup::normalized_tag(name, &mut buffer);
    macro_rules! elements {
        ($($group:literal [$($name:literal),+ $(,)?]),+ $(,)?) => {
            match name {
                $($($name => if closing {
                    &[concat!("meta.tag.", $group, ".", $name, ".end.html")]
                } else {
                    &[concat!("meta.tag.", $group, ".", $name, ".start.html")]
                },)+)+
                _ if name.contains('-') && closing => &["meta.tag.custom.end.html"],
                _ if name.contains('-') => &["meta.tag.custom.start.html"],
                _ => &["meta.tag.other.unrecognized.html.derivative"],
            }
        };
    }
    match name {
        "base" => &["meta.tag.metadata.base.void.html"],
        "link" => &["meta.tag.metadata.link.void.html"],
        "meta" => &["meta.tag.metadata.meta.void.html"],
        "input" => &["meta.tag.structure.input.void.html"],
        "hr" => &["meta.tag.structure.hr.void.html"],
        "col" => &["meta.tag.structure.col.void.html"],
        "br" => &["meta.tag.inline.br.void.html"],
        "wbr" => &["meta.tag.inline.wbr.void.html"],
        "area" => &["meta.tag.inline.area.void.html"],
        "img" => &["meta.tag.object.img.void.html"],
        "source" => &["meta.tag.object.source.void.html"],
        "embed" => &["meta.tag.object.embed.void.html"],
        "track" => &["meta.tag.object.track.void.html"],
        "param" => &["meta.tag.object.param.void.html"],
        _ => elements!(
            "metadata" ["noscript", "script", "style", "title"],
            "structure" [
                "address", "article", "aside", "blockquote", "body", "button", "caption",
                "colgroup", "datalist", "dd", "details", "dialog", "div", "dl", "dt",
                "fieldset", "figcaption", "figure", "footer", "form", "head", "header",
                "hgroup", "html", "h1", "h2", "h3", "h4", "h5", "h6", "label", "legend",
                "li", "main", "map", "menu", "meter", "nav", "ol", "optgroup", "option",
                "output", "p", "pre", "progress", "section", "select", "slot", "summary",
                "table", "tbody", "td", "template", "textarea", "tfoot", "th", "thead",
                "tr", "ul"
            ],
            "inline" [
                "a", "abbr", "b", "bdi", "bdo", "cite", "code", "data", "del", "dfn",
                "em", "i", "ins", "kbd", "mark", "q", "rp", "rt", "ruby", "s", "samp",
                "small", "span", "strong", "sub", "sup", "time", "u", "var"
            ],
            "object" ["audio", "canvas", "iframe", "object", "picture", "video"]
        ),
    }
}

fn keyword(name: &str) -> Scopes {
    macro_rules! directives {
        ($($word:literal),+) => {
            match name {
                $($word => &[concat!("keyword.control.razor.directive.", $word)],)+
                _ => &[],
            }
        };
    }
    match name {
        "if" => &["keyword.control.conditional.if.cs"],
        "else" => &["keyword.control.conditional.else.cs"],
        "for" => &["keyword.control.loop.for.cs"],
        "foreach" => &["keyword.control.loop.foreach.cs"],
        "while" => &["keyword.control.loop.while.cs"],
        "do" => &["keyword.control.loop.do.cs"],
        "switch" => &["keyword.control.switch.cs"],
        "using" => &["keyword.other.using.cs"],
        "lock" => &["keyword.other.lock.cs"],
        "try" => &["keyword.control.try.cs"],
        "catch" => &["keyword.control.try.catch.cs"],
        "finally" => &["keyword.control.try.finally.cs"],
        _ => directives!(
            "page",
            "inject",
            "inherits",
            "implements",
            "model",
            "layout",
            "attribute",
            "namespace",
            "typeparam",
            "preservewhitespace",
            "rendermode",
            "code",
            "functions",
            "section",
            "addTagHelper",
            "removeTagHelper",
            "tagHelperPrefix"
        ),
    }
}

fn statement(name: &str) -> Scopes {
    match name {
        "if" => &["meta.statement.if.razor"],
        "else" => &["meta.statement.else.razor"],
        "for" => &["meta.statement.for.razor"],
        "foreach" => &["meta.statement.foreach.razor"],
        "while" => &["meta.statement.while.razor"],
        "do" => &["meta.statement.do.razor"],
        "switch" => &["meta.statement.switch.razor"],
        "using" => &["meta.statement.using.razor"],
        "lock" => &["meta.statement.lock.razor"],
        "try" => &["meta.statement.try.razor"],
        "catch" => &["meta.statement.catch.razor"],
        "finally" => &["meta.statement.finally.razor"],
        _ => &[],
    }
}
