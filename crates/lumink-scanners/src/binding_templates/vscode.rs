//! Scope paths from Volar 3.3.14 and wx-minapp/minapp-vscode 2.4.14.

use super::{BindingTemplate, Part, Scopes, Token, Vue, Wxml, component};

pub(super) fn vscode(language: BindingTemplate, part: Part<'_>) -> Scopes {
    use Part::*;
    match part {
        Html(fragment) => match (language, fragment.html()) {
            (Vue, Some(Token::Tag("template" | "script" | "style", _) | Token::Embedded)) => &[],
            (Vue, Some(Token::Tag(name, false))) if component(name) => component_tag(name),
            (Vue, Some(Token::Tag(name, true))) if component(name) => {
                &["meta.tag.other.unrecognized.html.derivative"]
            }
            (Wxml, Some(Token::Tag(name, _))) => wx_tag(name),
            (Wxml, Some(Token::Attribute("id"))) => &["meta.attribute-with-value.id.html"],
            (
                Wxml,
                Some(
                    Token::Attribute(_)
                    | Token::Equals
                    | Token::InlineStyle
                    | Token::InlineScript
                    | Token::StyleValue
                    | Token::ScriptValue,
                ),
            ) => &[],
            _ => fragment.vscode(),
        },
        TemplateBody => &["text.html.derivative"],
        SectionAttributes => &["meta.tag-stuff"],
        TagEdge(true) => &["punctuation.definition.tag.begin.html.vue"],
        TagEdge(false) => &["punctuation.definition.tag.end.html.vue"],
        TagName(name) if language == Wxml => wx_name(name),
        TagName("template") => &["entity.name.tag.template.html.vue"],
        TagName("script") => &["entity.name.tag.script.html.vue"],
        TagName("style") => &["entity.name.tag.style.html.vue"],
        TagName(_) => &["entity.name.tag.html.vue"],
        Component | WxKeyword | WxDirective | WxSpecial | WxText | Wxs => &[],
        Directive("v-if" | "v-else-if" | "v-else" | "v-for") => {
            &["meta.attribute.directive.control.vue"]
        }
        Directive(_) => &["meta.attribute.directive.vue"],
        DirectiveName("v-for") => &["keyword.control.loop.vue"],
        DirectiveName("v-if" | "v-else-if" | "v-else") => &["keyword.control.conditional.vue"],
        DirectiveName(_) | Argument | Modifier => &["entity.other.attribute-name.html.vue"],
        Shorthand(b'@') => &["punctuation.attribute-shorthand.event.html.vue"],
        Shorthand(b'#') => &["punctuation.attribute-shorthand.slot.html.vue"],
        Shorthand(_) => &["punctuation.attribute-shorthand.bind.html.vue"],
        Equals if language == Wxml => &["punctuation.separator.key-value.html"],
        // A modifier's dot separates the suffix, unlike a leading .prop binding.
        Colon | Equals | ArgumentEdge | ModifierDot => {
            &["punctuation.separator.key-value.html.vue"]
        }
        Binding => &[],
        Quote(true) if language == Wxml => &["string.quoted.start.html"],
        Quote(false) if language == Wxml => &["string.quoted.end.html"],
        Quote(true) => &["punctuation.definition.string.begin.html.vue"],
        Quote(false) => &["punctuation.definition.string.end.html.vue"],
        Expression => &["source.ts.embedded.html.vue"],
        Interpolation if language == Wxml => &["expression.embedded.wxml"],
        Interpolation => &["expression.embedded.vue"],
        InterpolationEdge(_) if language == Wxml => &["support.constant.handlebars.wxml"],
        InterpolationEdge(true) => &["punctuation.definition.interpolation.begin.html.vue"],
        InterpolationEdge(false) => &["punctuation.definition.interpolation.end.html.vue"],
        InterpolationBody if language == Wxml => &["markup.blob", "markup.heading"],
        InterpolationBody => &["source.ts.embedded.html.vue"],
        WxId => &["entity.other.attribute-name.id.html"],
        WxIdText => &["meta.toc-list.id.html"],
        WxEvent => &["meta.directive.wxml"],
        WxHandler => &["source.directive.wxml"],
        WxHandlerText => &["support.function.wxml"],
    }
}

// Volar interpolates the component name into the scope dynamically. Keep
// complete paths for framework components and the shared prefix otherwise.
fn component_tag(name: &str) -> Scopes {
    match name {
        "Transition" => &["meta.tag.structure.Transition.start.html.vue"],
        "TransitionGroup" => &["meta.tag.structure.TransitionGroup.start.html.vue"],
        "KeepAlive" => &["meta.tag.structure.KeepAlive.start.html.vue"],
        "Teleport" => &["meta.tag.structure.Teleport.start.html.vue"],
        "Suspense" => &["meta.tag.structure.Suspense.start.html.vue"],
        _ => &["meta.tag.structure"],
    }
}

fn wx_tag(name: &str) -> Scopes {
    match name {
        "template" | "wxs" => &[],
        "button" | "input" | "label" | "img" | "textarea" => &["meta.tag.inline.any.html"],
        "form" => &["meta.tag.block.any.html"],
        _ => &["meta.tag.other.html"],
    }
}

fn wx_name(name: &str) -> Scopes {
    match name {
        "template" | "wxs" => &["entity.name.tag.style.html"],
        "button" | "input" | "label" | "img" | "textarea" => &["entity.name.tag.inline.any.html"],
        "form" => &["entity.name.tag.block.any.html"],
        _ => &["entity.name.tag.other.html"],
    }
}
