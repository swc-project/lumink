use super::{Part, Pug};
use crate::{markup::Kind, projection::Scopes};

// Baw-Appie/zed-pug 0.0.4, languages/pug/highlights.scm (ff2c78fe).
// The generic keyword capture precedes a more specific one on the same span.
pub(super) fn zed(_: Pug, part: Part<'_>) -> Option<Kind> {
    Some(match part {
        Part::Embedded(fragment) | Part::TemplateExpr(fragment) => return fragment.zed(),
        Part::Tag => Kind::Tag,
        Part::Id | Part::Binding => Kind::Variable,
        Part::Class => Kind::Selector,
        Part::Comment => Kind::Comment,
        Part::Symbol | Part::NamedArgument => Kind::Symbol,
        Part::Clause("for" | "each" | "in" | "of" | "while") => Kind::TwigRepeat,
        Part::Clause("if" | "else" | "else if" | "unless") => Kind::TwigConditional,
        Part::Clause("block" | "mixin") => Kind::FunctionKeyword,
        Part::Clause("include") => Kind::Include,
        Part::Keyword => Kind::Keyword,
        Part::FilterName(_) | Part::MixinName { definition: false } => Kind::MethodCall,
        Part::MixinName { definition: true } => Kind::Function,
        Part::Delimiter => Kind::Delimiter,
        _ => return None,
    })
}

pub(super) fn root(_: Pug) -> Scopes {
    &["text.pug"]
}

// VS Code's built-in Pug grammar, davidrios/pug-tmbundle at ae1dd60c.
pub(super) fn vscode(_: Pug, part: Part<'_>) -> Scopes {
    match part {
        Part::Embedded(fragment) => fragment.vscode(),
        Part::TemplateExpr(_) => &[],
        Part::NamedArgument => &["meta.tag.other", "entity.other.attribute-name.tag.pug"],
        Part::CommentBlock { buffered: false } => &["comment.unbuffered.block.pug"],
        Part::CommentBlock { buffered: true } => &["string.comment.buffered.block.pug"],
        Part::Comment
        | Part::Keyword
        | Part::Clause(_)
        | Part::Delimiter
        | Part::Binding
        | Part::Symbol => &[],
        Part::Doctype => &["meta.tag.sgml.doctype.html"],
        Part::Import => &["meta.first-class.pug"],
        Part::ImportKeyword => &["storage.type.import.include.pug"],
        Part::ImportTarget => &["variable.control.import.include.pug"],
        Part::FunctionMarker => &["storage.type.function.pug"],
        Part::MixinName { .. } => &["meta.tag.other", "entity.name.function.pug"],
        Part::Arguments => &["args.mixin.pug"],
        Part::Parameters => &["variable.parameter.function.js"],
        Part::ParamBegin => &["punctuation.definition.parameters.begin.js"],
        // Use the JS closer. The bundled Pug grammar assigns begin.js to both ends.
        Part::ParamEnd => &["punctuation.definition.parameters.end.js"],
        Part::Control { each: false } => &["meta.control.flow.pug"],
        Part::Control { each: true } => &["meta.control.flow.pug.each"],
        Part::Iterator => &["variable.other.pug.each-var"],
        Part::Membership("in") => &["keyword.operator.expression.in.js"],
        Part::Membership(_) => &["keyword.operator.expression.of.js"],
        Part::Condition => &["js.embedded.control.flow.pug"],
        Part::CaseTag => &["tag.case.control.flow.pug"],
        Part::Filter("scss") => &["source.css.scss.filter.pug"],
        Part::Filter("sass") => &["source.sass.filter.pug"],
        Part::Filter("less") => &["source.less.filter.pug"],
        Part::Filter("coffee" | "coffeescript" | "coffee-script") => {
            &["source.coffeescript.filter.pug"]
        }
        Part::Filter("uglify-js") => &["source.js.filter.pug"],
        Part::Filter(_) => &[],
        Part::FilterName("scss") => &["constant.language.name.scss.filter.pug"],
        Part::FilterName("sass") => &["constant.language.name.sass.filter.pug"],
        Part::FilterName("less") => &["constant.language.name.less.filter.pug"],
        Part::FilterName("stylus") => &["constant.language.name.stylus.filter.pug"],
        Part::FilterName("coffee" | "coffeescript" | "coffee-script") => {
            &["constant.language.name.coffeescript.filter.pug"]
        }
        Part::FilterName("uglify-js") => &["constant.language.name.js.filter.pug"],
        Part::FilterName(_) => &[
            "name.generic.filter.pug",
            "constant.language.name.generic.filter.pug",
        ],
        Part::Tag | Part::ComputedTag => &["meta.tag.other", "entity.name.tag.pug"],
        Part::Id => &[
            "meta.selector.css",
            "entity.other.attribute-name.id.css.pug",
        ],
        Part::Class => &[
            "meta.selector.css",
            "entity.other.attribute-name.class.css.pug",
        ],
        Part::Attributes | Part::Spread | Part::Raw => &["meta.tag.other"],
        Part::Paren => &["constant.name.attribute.tag.pug"],
        Part::Attribute => &["entity.other.attribute-name.tag.pug"],
        Part::Value => &["attribute_value"],
        Part::SpreadMark => &["entity.name.function.pug"],
        Part::SpreadName => &["storage.type.keyword.pug"],
        Part::Code => &["source.js"],
        Part::Print => &["constant"],
        Part::Dot => &["storage.type.function.pug.dot-block-dot"],
        Part::Text => &["text.block.pug"],
        Part::Pipe => &["text.block.pipe.pug"],
        Part::Entity => &["constant.character.entity.html.text.pug"],
        Part::Html => &["html"],
        Part::Interpolation => &["string.interpolated.pug"],
        Part::Inline => &["inline.pug"],
        Part::InlineTag => &["tag.inline.pug"],
        Part::InlineMark => &["entity.name.function.pug"],
    }
}
