//! Scope vocabulary checked against the VS Code CSS, SCSS and Less grammars,
//! TheRealSyler/vscode-sass-indented and the Stylus grammar in
//! shikijs/textmate-grammars-themes. Shared CSS scopes also occur in SCSS and
//! Stylus. Keep their exceptions here, separate from the scanner.

mod keywords;

use super::{Entity as E, Function as F, Group as G, Part as P, Stylesheet, Stylesheet::*};
use crate::{ascii, projection::Scopes};

pub(crate) fn root(lang: Stylesheet) -> Scopes {
    match lang {
        Css => &["source.css"],
        Scss => &["source.css.scss"],
        Less => &["source.css.less"],
        Sass => &["source.sass"],
        Stylus => &["source.stylus"],
    }
}

pub(super) fn vscode(lang: Stylesheet, part: P<'_>) -> Scopes {
    match part {
        P::Directive(rule) => at_rule(lang, rule, false),
        P::Header(rule) => at_rule(lang, rule, true),
        P::Block(rule) | P::BlockStart(rule) | P::BlockEnd(rule) => block(lang, rule, part),
        P::Literal("true" | "false" | "null") if lang == Stylus => &["constant.language.stylus"],
        P::Literal(word) => literal(lang, word),
        _ => match lang {
            Css => css(part),
            Scss => scss(part),
            Less => less(part),
            Sass => sass(part),
            Stylus => stylus(part),
        },
    }
}

fn css(part: P<'_>) -> Scopes {
    match part {
        P::Selector => &["meta.selector.css"],
        P::Entity(E::Id, _) => &["entity.other.attribute-name.id.css"],
        P::Entity(E::Class, _) => &["entity.other.attribute-name.class.css"],
        P::Entity(E::Element, _) => &["entity.other.attribute-name.pseudo-element.css"],
        P::Entity(E::Pseudo, name)
            if matches!(
                ascii::lowercase(name, &mut [0; 12]),
                Some("before" | "after" | "first-line" | "first-letter")
            ) =>
        {
            &["entity.other.attribute-name.pseudo-element.css"]
        }
        P::Entity(E::Pseudo, _) => &["entity.other.attribute-name.pseudo-class.css"],
        P::Marker => &["punctuation.definition.entity.css"],
        P::Tag => &["entity.name.tag.css"],
        P::Universal => &["entity.name.tag.wildcard.css"],
        P::Parent => &["entity.name.tag.nesting.css"],
        P::Combinator => &["keyword.operator.combinator.css"],
        P::Group(G::Attribute) => &["meta.attribute-selector.css"],
        P::Open(G::Attribute) => &["punctuation.definition.entity.begin.bracket.square.css"],
        P::Close(G::Attribute) => &["punctuation.definition.entity.end.bracket.square.css"],
        P::Attribute => &["entity.other.attribute-name.css"],
        P::AttributeOperator => &["keyword.operator.pattern.css"],
        P::At => &["punctuation.definition.keyword.css"],
        P::Keyframe => &["variable.parameter.keyframe-list.css"],
        P::KeyframeOffset => &["entity.other.keyframe-offset.css"],
        P::MediaType => &["support.constant.media.css"],
        P::Feature => &["support.type.property-name.media.css"],
        P::Logic("and") => &["keyword.operator.logical.and.media.css"],
        P::Logic("or") => &["keyword.operator.logical.or.media.css"],
        P::Logic("not") => &["keyword.operator.logical.not.media.css"],
        P::Logic("only") => &["keyword.operator.logical.only.media.css"],
        P::Open(G::Media) => &["punctuation.definition.parameters.begin.bracket.round.css"],
        P::Close(G::Media) => &["punctuation.definition.parameters.end.bracket.round.css"],
        P::Property(name) if keywords::vendored(name) => &[
            "meta.property-name.css",
            "support.type.vendored.property-name.css",
        ],
        P::Property(_) => &["meta.property-name.css", "support.type.property-name.css"],
        P::CustomProperty => &["variable.css"],
        P::CustomReference => &["variable.argument.css"],
        P::Separator => &["punctuation.separator.key-value.css"],
        P::Comma => &["punctuation.separator.list.comma.css"],
        P::Terminator | P::RuleEnd => &["punctuation.terminator.rule.css"],
        P::GradientOperator => &["keyword.operator.gradient.css"],
        P::ColorMixIn => &["variable.parameter.misc.css"],
        P::Operator => &["keyword.operator.arithmetic.css"],
        P::Value => &["meta.property-value.css"],
        P::Flag("important") => &["keyword.other.important.css"],
        P::Color => &["constant.other.color.rgb-value.hex.css"],
        P::Hash => &["punctuation.definition.constant.css"],
        P::Number => &["constant.numeric.css"],
        P::Unit(unit) => unit_scope(unit),
        P::Call(name) => css_function(name).0,
        P::Function(name) => css_function(name).1,
        P::RawArgument => &["variable.parameter.url.css"],
        P::Open(G::Function) => &["punctuation.section.function.begin.bracket.round.css"],
        P::Close(G::Function) => &["punctuation.section.function.end.bracket.round.css"],
        P::String(b'"') => &["string.quoted.double.css"],
        P::String(_) => &["string.quoted.single.css"],
        P::QuoteStart => &["punctuation.definition.string.begin.css"],
        P::QuoteEnd => &["punctuation.definition.string.end.css"],
        P::Escape { hex: true } => &["constant.character.escape.codepoint.css"],
        P::Escape { .. } => &["constant.character.escape.css"],
        P::Comment { .. } => &["comment.block.css"],
        P::CommentStart { .. } => &["punctuation.definition.comment.begin.css"],
        P::CommentEnd => &["punctuation.definition.comment.end.css"],
        _ => &[],
    }
}

// The call and its name have independent scopes. In particular, transforms
// highlight the name without wrapping their arguments in a function scope.
fn css_function(function: F<'_>) -> (Scopes, Scopes) {
    const MISC: Scopes = &["support.function.misc.css"];
    match function {
        F::Variable => (&["meta.function.variable.css"], MISC),
        F::Url => (&["meta.function.url.css"], &["support.function.url.css"]),
        F::Calc => (&["meta.function.calc.css"], &["support.function.calc.css"]),
        F::Color => (&["meta.function.color.css"], MISC),
        F::Gradient => (
            &["meta.function.gradient.css"],
            &["support.function.gradient.css"],
        ),
        F::Timing => (
            &["meta.function.timing-function.css"],
            &["support.function.timing-function.css"],
        ),
        F::Transform => (&[], &["support.function.transform.css"]),
        F::ColorMix | F::Other(_) => (&["meta.function.misc.css"], MISC),
    }
}

fn scss(part: P<'_>) -> Scopes {
    match part {
        P::Selector | P::Call(_) => &[],
        P::Parent => &["entity.name.tag.reference.scss"],
        P::Universal => &["entity.name.tag.wildcard.scss"],
        P::Entity(E::Placeholder, _) => &["entity.other.attribute-name.placeholder.css"],
        P::At => &["punctuation.definition.keyword.scss"],
        P::Logic("in" | "from" | "to" | "through") => &["keyword.control.operator"],
        P::Logic(_) => &["keyword.operator.logical.scss"],
        P::Mixin(_) => &["entity.name.function.scss"],
        P::Dot => &["punctuation.access.module.scss"],
        P::Group(G::Map) => &["meta.definition.variable.map.scss"],
        P::Open(G::Map) => &["punctuation.definition.map.begin.bracket.round.scss"],
        P::Close(G::Map) => &["punctuation.definition.map.end.bracket.round.scss"],
        P::MapKey => &["support.type.map.key.scss"],
        P::Group(G::Media) => &["meta.property-list.media-query.scss"],
        P::Feature => &[
            "meta.property-name.media-query.scss",
            "support.type.property-name.media.css",
        ],
        P::MediaValue => &["meta.property-value.media-query.scss"],
        P::Open(G::Media) => &["punctuation.definition.media-query.begin.bracket.round.scss"],
        P::Close(G::Media) => &["punctuation.definition.media-query.end.bracket.round.scss"],
        P::Open(G::Parameters) => &["punctuation.definition.parameters.begin.bracket.round.scss"],
        P::Close(G::Parameters) => &["punctuation.definition.parameters.end.bracket.round.scss"],
        P::Definition => &["meta.definition.variable.scss"],
        P::Property(_) => &[
            "meta.property-name.scss",
            "meta.property-name.css",
            "support.type.property-name.css",
        ],
        P::Module
        | P::CustomProperty
        | P::CustomReference
        | P::Variable
        | P::Binding
        | P::Parameter => &["variable.scss"],
        P::Separator => &["punctuation.separator.key-value.scss"],
        P::Terminator => &["punctuation.terminator.rule.scss"],
        P::Comma => &["punctuation.separator.delimiter.scss"],
        P::Comparison => &["keyword.operator.comparison.scss"],
        P::Operator => &["keyword.operator.scss"],
        P::Value => &["meta.property-value.scss"],
        P::Flag("important") => &["keyword.other.important.scss"],
        P::Flag("default") => &["keyword.other.default.scss"],
        P::Flag("optional") => &["keyword.other.optional.scss"],
        P::Function(_) => &["support.function.misc.scss"],
        P::RawArgument => &["variable.parameter.url.scss"],
        P::Open(G::Function) | P::Close(G::Function) => &["punctuation.section.function.scss"],
        P::Interpolation => &["variable.interpolation.scss"],
        P::InterpolationStart => &["punctuation.definition.interpolation.begin.bracket.curly.scss"],
        P::InterpolationEnd => &["punctuation.definition.interpolation.end.bracket.curly.scss"],
        P::String(b'"') => &["string.quoted.double.scss"],
        P::String(_) => &["string.quoted.single.scss"],
        P::QuoteStart => &["punctuation.definition.string.begin.scss"],
        P::QuoteEnd => &["punctuation.definition.string.end.scss"],
        P::Escape { .. } => &["constant.character.escape.scss"],
        P::Comment { line: true } => &["comment.line.scss"],
        P::Comment { line: false } => &["comment.block.scss"],
        P::CommentStart { .. } | P::CommentEnd => &["punctuation.definition.comment.scss"],
        _ => css(part),
    }
}

fn less(part: P<'_>) -> Scopes {
    match part {
        P::Selector => &["meta.selector.less"],
        P::Entity(E::Id, _) => &["entity.other.attribute-name.id.less"],
        P::Entity(E::Class, _) => &["entity.other.attribute-name.class.less"],
        P::Entity(E::Pseudo, _) | P::Call(_) => &["meta.function-call.less"],
        P::Name(E::Pseudo) => &["entity.other.attribute-name.pseudo-class.less"],
        P::Entity(E::Element, _) => &["entity.other.attribute-name.pseudo-element.less"],
        P::Marker => &["punctuation.definition.entity.less"],
        P::Tag => &["entity.name.tag.less"],
        P::Universal => &["entity.name.tag.wildcard.less"],
        P::Parent => &[
            "entity.other.attribute-name.parent.less",
            "punctuation.definition.entity.less",
        ],
        P::Combinator => &["keyword.operator.less"],
        P::Group(G::Attribute) => &["meta.attribute-selector.less"],
        P::Open(G::Attribute) | P::Close(G::Attribute) => &["punctuation.definition.entity.less"],
        P::Attribute => &["entity.other.attribute-name.less"],
        P::AttributeOperator => &["keyword.operator.attribute-selector.less"],
        P::At => &["punctuation.definition.keyword.less"],
        P::MediaType => &["support.constant.media.less"],
        P::Feature => &["support.type.property-name.media.less"],
        P::Logic(_) => &["keyword.operator.logic.media.less"],
        P::Guard => &["meta.conditional.guarded-namespace.less"],
        P::When => &["keyword.control.conditional.less"],
        P::Comparison => &["keyword.operator.logical.less"],
        P::Group(G::Function) => &[],
        P::Group(_) => &["meta.group.less"],
        P::Open(_) => &["punctuation.definition.group.begin.less"],
        P::Close(_) => &["punctuation.definition.group.end.less"],
        P::Property(_) => &["support.type.property-name.less"],
        P::CustomProperty | P::CustomReference => &["support.type.custom-property.less"],
        P::CustomPrefix => &["punctuation.definition.custom-property.less"],
        P::CustomName => &["support.type.custom-property.name.less"],
        P::Variable | P::Binding | P::Interpolation => &["variable.other.readwrite.less"],
        P::VariablePrefix => &["punctuation.definition.variable.less"],
        P::VariableName => &["support.other.variable.less"],
        P::InterpolationStart | P::InterpolationEnd => &["punctuation.definition.expression.less"],
        P::Separator => &["punctuation.separator.key-value.less"],
        P::Terminator | P::RuleEnd => &["punctuation.terminator.rule.less"],
        P::Comma | P::Bang => &["punctuation.separator.less"],
        P::Operator => &["keyword.operator.arithmetic.less"],
        P::Definition | P::Value => &["meta.property-value.less"],
        P::Unquoted(word) => match literal(Less, word) {
            [] => &["string.unquoted.less"],
            scopes => scopes,
        },
        P::Flag("important") => &["keyword.other.important.less"],
        P::Color => &["constant.other.color.rgb-value.less"],
        P::Hash => &["punctuation.definition.constant.less"],
        P::Number => &["constant.numeric.less"],
        P::Unit(_) => &["keyword.other.unit.less"],
        P::Function(F::Other("var")) => &["support.function.var.less"],
        P::Function(F::Other("url")) => &["support.function.url.less"],
        P::Function(F::Other("calc")) => &["support.function.calc.less"],
        P::Function(F::Other("rgb" | "rgba" | "hsl" | "hsla")) => &["support.function.color.less"],
        P::Function(F::Other("lighten" | "darken" | "fade" | "mix" | "saturate")) => {
            &["support.function.color-operation.less"]
        }
        P::String(b'"') => &["string.quoted.double.less"],
        P::String(_) => &["string.quoted.single.less"],
        P::QuoteStart => &["punctuation.definition.string.begin.less"],
        P::QuoteEnd => &["punctuation.definition.string.end.less"],
        P::Escape { .. } => &["constant.character.escape.less"],
        P::Comment { line: true } => &["comment.line.double-slash.less"],
        P::Comment { line: false } => &["comment.block.less"],
        P::CommentStart { .. } | P::CommentEnd => &["punctuation.definition.comment.less"],
        _ => &[],
    }
}

fn sass(part: P<'_>) -> Scopes {
    match part {
        P::Entity(E::Class, _) => &["entity.other.attribute-name.class.css.sass"],
        P::Entity(E::Id, _) => &["entity.other.attribute-name.id.css.sass"],
        P::Entity(E::Placeholder, _) => {
            &["entity.other.inherited-class.placeholder-selector.css.sass"]
        }
        P::Entity(_, _) => &["entity.other.attribute-name.pseudo-class.css.sass"],
        P::Tag | P::Parent => &["entity.name.tag.css.sass.symbol"],
        P::Group(G::Attribute) => &["entity.other.attribute-selector.sass"],
        P::Mixin("+" | "include") => &["support.function.name.sass.library"],
        P::Mixin(_) => &["support.function.name.sass", "entity.name.function"],
        P::Module => &["constant.character.module.name"],
        P::Dot => &["constant.numeric.module.dot"],
        P::Property(_) => &["support.type.property-name.css.sass.prop.name"],
        P::Value => &["meta.property-list.css.sass.prop"],
        P::Definition => &["sass.script.maps"],
        P::Binding => &["variable.other.name"],
        P::Variable => &["variable.other.value"],
        P::Parameter => &["variable.other.root"],
        P::CustomProperty | P::CustomReference => &["variable.css"],
        P::Comma => &["comment.punctuation.comma.sass"],
        P::Operator | P::Combinator | P::Universal => &["keyword.operator.sass"],
        P::Color => &["constant.language.color.rgb-value.css.sass"],
        P::Magnitude => &["constant.numeric.css.sass"],
        P::Unit(_) => &["keyword.control.unit.css.sass"],
        P::Function(_) | P::Open(G::Function | G::Parameters) => &["entity.name.function"],
        P::Close(G::Function | G::Parameters) => &["entity.name.function.close"],
        P::Interpolation => &["support.function.interpolation.sass"],
        P::Flag(_) => &["keyword.other.important.css.sass"],
        P::String(b'"') | P::RawArgument => &["string.quoted.double.css.sass"],
        P::String(_) => &["string.quoted.single.css.sass"],
        P::Comment { line: true } => &["comment.line.sass"],
        P::Comment { line: false } => &["comment.block.sass"],
        _ => &[],
    }
}

fn stylus(part: P<'_>) -> Scopes {
    match part {
        P::Selector => &[],
        P::Variable | P::Binding => &["variable.stylus"],
        P::Control("in" | "is" | "defined") => &["keyword.other.stylus"],
        P::Control("and" | "or" | "not") => &["keyword.operator.stylus"],
        P::Control(_) => &["keyword.control.stylus"],
        P::Keyframe => &["entity.name.function.keyframe.stylus"],
        P::At => &["punctuation.definition.keyword.stylus"],
        P::Parent | P::Universal => &["meta.selector.stylus"],
        P::Operator | P::Combinator => &["keyword.operator.stylus"],
        P::Open(G::Attribute) | P::Close(G::Attribute) => &["punctuation.definition.entity.css"],
        P::Attribute => &["entity.other.attribute-name.attribute.css"],
        P::AttributeOperator => &["punctuation.separator.operator.css"],
        P::Declaration => &["meta.property-list.css"],
        P::Property(_) => &["support.type.property-name.css"],
        P::ImplicitSeparator => &["punctuation.separator.key-value.css"],
        P::Unit(_) => &["keyword.other.unit.css"],
        P::Color => &["constant.other.color.rgb-value.css"],
        P::Interpolation => &["meta.interpolation.stylus"],
        P::InterpolationStart | P::InterpolationEnd => &["meta.brace.curly"],
        P::Call(F::Other(name)) => stylus_function(name).0,
        P::Function(F::Other(name)) => stylus_function(name).1,
        P::ParameterSeparator => &["punctuation.separator.parameter.css"],
        P::RawArgument => &["string.css"],
        P::Open(G::Function) | P::Close(G::Function) => &["punctuation.section.function.css"],
        P::Comment { line: true } => &["comment.line.double-slash.stylus"],
        P::CommentStart { line: true } => &["punctuation.definition.comment.stylus"],
        _ => css(part),
    }
}

fn stylus_function(name: &str) -> (Scopes, Scopes) {
    macro_rules! css {
        ($kind:literal) => {
            (
                &[concat!("meta.function.", $kind, ".css")],
                &[concat!("support.function.", $kind, ".css")],
            )
        };
    }
    match name {
        "format" | "url" | "local" => css!("misc"),
        "counter" => css!("misc.counter"),
        "counters" => css!("misc.counters"),
        "attr" => css!("misc.attr"),
        "calc" => css!("misc.calc"),
        "cubic-bezier" => css!("timing.cubic-bezier"),
        "steps" => css!("timing.steps"),
        "linear-gradient"
        | "radial-gradient"
        | "repeating-linear-gradient"
        | "repeating-radial-gradient" => css!("gradient"),
        "blur" | "brightness" | "contrast" | "grayscale" | "hue-rotate" | "invert" | "opacity"
        | "saturate" | "sepia" => css!("filter"),
        "drop-shadow" => css!("filter.drop-shadow"),
        "matrix" | "matrix3d" | "perspective" | "rotate" | "rotate3d" | "rotateX" | "rotateY"
        | "rotateZ" | "rotatex" | "rotatey" | "rotatez" | "scale" | "scale3d" | "scaleX"
        | "scaleY" | "scaleZ" | "scalex" | "scaley" | "scalez" | "skew" | "skewX" | "skewY"
        | "skewx" | "skewy" | "translate" | "translate3d" | "translateX" | "translateY"
        | "translateZ" | "translatex" | "translatey" | "translatez" => css!("transform"),
        _ => (&["meta.function.stylus"], &["entity.name.function.stylus"]),
    }
}

// Both levels carry the at-rule name. Generate only static scope strings for
// the recognized vocabulary, never intern identifiers from the source.
fn at_rule(lang: Stylesheet, rule: &str, header: bool) -> Scopes {
    macro_rules! rules {
        ($ext:literal, $($name:literal),+) => {
            match rule {
                $($name => return if header {
                    &[concat!("meta.at-rule.", $name, ".", $ext)]
                } else {
                    &[concat!("keyword.control.at-rule.", $name, ".", $ext)]
                },)+
                _ => {}
            }
        }
    }
    match lang {
        Css => {
            if header {
                match rule {
                    "media" => return &["meta.at-rule.media.header.css"],
                    "supports" => return &["meta.at-rule.supports.header.css"],
                    "keyframes" => return &["meta.at-rule.keyframes.header.css"],
                    "layer" => return &["meta.at-rule.layer.header.css"],
                    _ => {}
                }
            }
            rules!(
                "css",
                "media",
                "supports",
                "keyframes",
                "layer",
                "import",
                "font-face",
                "namespace",
                "page",
                "charset"
            );
            if header {
                &["meta.at-rule.header.css"]
            } else {
                &["keyword.control.at-rule.css"]
            }
        }
        Scss => {
            rules!(
                "scss",
                "media",
                "supports",
                "keyframes",
                "import",
                "namespace",
                "page",
                "charset",
                "use",
                "forward",
                "include",
                "mixin",
                "extend",
                "function",
                "at-root"
            );
            match (header, rule) {
                (true, "if") => &["meta.at-rule.if.scss"],
                (false, "if") => &["keyword.control.if.scss"],
                (true, "else") => &["meta.at-rule.else.scss"],
                (false, "else") => &["keyword.control.else.scss"],
                (true, "each") => &["meta.at-rule.each.scss"],
                (false, "each") => &["keyword.control.each.scss"],
                (true, "for") => &["meta.at-rule.for.scss"],
                (false, "for") => &["keyword.control.for.scss"],
                (true, "while") => &["meta.at-rule.while.scss"],
                (false, "while") => &["keyword.control.while.scss"],
                (true, "return") => &["meta.at-rule.return.scss"],
                (false, "return") => &["keyword.control.return.scss"],
                _ => at_rule(Css, rule, header),
            }
        }
        Less => {
            rules!(
                "less",
                "media",
                "supports",
                "container",
                "import",
                "font-face",
                "namespace",
                "page",
                "charset"
            );
            &[]
        }
        Sass if header => &[],
        Sass => match rule {
            "=" | "mixin" => &[
                "support.function.name.sass",
                "keyword.control.at-rule.css.sass",
            ],
            "+" | "include" => &[
                "support.function.name.sass.library",
                "keyword.control.at-rule.css.sass",
            ],
            "use" => &["keyword.control.at-rule.css.sass.use"],
            _ => &["keyword.control.at-rule.css.sass"],
        },
        Stylus => {
            rules!("stylus", "media", "keyframes");
            if header {
                &["meta.at-rule.css.stylus"]
            } else {
                &["keyword.control.at-rule.css.stylus"]
            }
        }
    }
}

fn block(lang: Stylesheet, rule: &str, part: P<'_>) -> Scopes {
    let (outer, begin, end): (Scopes, Scopes, Scopes) = match (lang, rule) {
        (Css, "media") => (
            &["meta.at-rule.media.body.css"],
            &["punctuation.section.media.begin.bracket.curly.css"],
            &["punctuation.section.media.end.bracket.curly.css"],
        ),
        (Css, "supports") => (
            &["meta.at-rule.supports.body.css"],
            &["punctuation.section.supports.begin.bracket.curly.css"],
            &["punctuation.section.supports.end.bracket.curly.css"],
        ),
        (Css, "keyframes") => (
            &["meta.at-rule.keyframes.body.css"],
            &["punctuation.section.keyframes.begin.bracket.curly.css"],
            &["punctuation.section.keyframes.end.bracket.curly.css"],
        ),
        (Css, "layer") => (
            &["meta.at-rule.layer.body.css"],
            &["punctuation.section.layer.begin.bracket.curly.css"],
            &["punctuation.section.layer.end.bracket.curly.css"],
        ),
        (Css, _) => (
            &["meta.property-list.css"],
            &["punctuation.section.property-list.begin.bracket.curly.css"],
            &["punctuation.section.property-list.end.bracket.curly.css"],
        ),
        (Scss, _) => (
            match rule {
                "each" => &["meta.at-rule.each.scss", "meta.property-list.scss"],
                "while" => &["meta.at-rule.while.scss", "meta.property-list.scss"],
                _ => &["meta.property-list.scss"],
            },
            &["punctuation.section.property-list.begin.bracket.curly.scss"],
            &["punctuation.section.property-list.end.bracket.curly.scss"],
        ),
        (Less, _) => (
            &["meta.property-list.less"],
            &["punctuation.definition.block.begin.less"],
            &["punctuation.definition.block.end.less"],
        ),
        (Stylus, _) => (
            &["meta.brace.curly.css"],
            &["punctuation.section.property-list.begin.css"],
            &["punctuation.section.property-list.end.css"],
        ),
        (Sass, _) => return &[],
    };
    match part {
        P::Block(_) if lang == Less && matches!(rule, "media" | "supports" | "container") => &[],
        P::Block(_) => outer,
        P::BlockStart(_) => begin,
        _ => end,
    }
}

fn unit_scope(unit: &str) -> Scopes {
    macro_rules! units {
        ($($name:literal),+) => {
            match ascii::lowercase(unit, &mut [0; 5]) {
                Some("%") => &["keyword.other.unit.percentage.css"],
                $(Some($name) => &[concat!("keyword.other.unit.", $name, ".css")],)+
                _ => &[],
            }
        }
    }
    units!(
        "px", "em", "rem", "pt", "ex", "ch", "fr", "cm", "mm", "in", "pc", "q", "lh", "rlh", "ic",
        "ric", "cap", "rcap", "rch", "rex", "vh", "vw", "vi", "vb", "vmin", "vmax", "svh", "svw",
        "svi", "svb", "lvh", "lvw", "lvi", "lvb", "dvh", "dvw", "dvi", "dvb", "cqw", "cqh", "cqi",
        "cqb", "cqmin", "cqmax", "dpi", "dpcm", "dppx", "s", "ms", "deg", "rad", "grad", "turn",
        "hz", "khz"
    )
}

fn literal(lang: Stylesheet, word: &str) -> Scopes {
    if lang == Sass {
        return &[
            "meta.property-value.css.sass",
            "support.constant.property-value.css.sass",
        ];
    }
    let mut scratch = [0; 26];
    let Some(lower) = ascii::lowercase(word, &mut scratch) else {
        return &[];
    };
    match lower {
        "red" | "blue" | "green" | "purple" | "lime" | "teal" | "navy" | "yellow" | "maroon"
        | "olive" | "gray" | "white" | "silver" | "black" | "orange" | "aqua" | "fuchsia" => {
            if lang == Less {
                &["support.constant.color.w3c-standard-color-name.less"]
            } else {
                &["support.constant.color.w3c-standard-color-name.css"]
            }
        }
        "rebeccapurple" | "hotpink" | "pink" | "violet" | "gold" | "brown" | "coral" | "cyan"
        | "tomato" | "yellowgreen" | "steelblue" | "royalblue" | "skyblue" | "aliceblue"
        | "lightblue" | "magenta" | "grey" | "lightgray" | "darkgray" | "crimson" | "indigo" => {
            if lang == Less {
                &["support.constant.color.w3c-extended-color-keywords.less"]
            } else {
                &["support.constant.color.w3c-extended-color-name.css"]
            }
        }
        "currentcolor" if lang != Less => &["support.constant.color.current.css"],
        _ if lang == Css => keywords::value(lower),
        "auto" | "none" | "normal" | "inherit" | "initial" | "unset" | "revert" | "transparent"
        | "block" | "flex" | "grid" | "inline" | "inline-block" | "inline-flex" | "inline-grid"
        | "center" | "left" | "right" | "top" | "bottom" | "middle" | "row" | "column" | "wrap"
        | "nowrap" | "flex-start" | "flex-end" | "space-between" | "space-around"
        | "space-evenly" | "start" | "end" | "stretch" | "static" | "absolute" | "relative"
        | "fixed" | "sticky" | "solid" | "dashed" | "dotted" | "double" | "border-box"
        | "content-box" | "hidden" | "visible" | "scroll" | "pointer" | "default" | "bold"
        | "italic" | "underline" | "uppercase" | "lowercase" | "capitalize" | "monospace"
        | "sans-serif" | "serif" | "no-repeat" | "cover" | "contain" | "all" | "ease"
        | "ease-in" | "ease-out" | "ease-in-out" | "linear" | "infinite" | "forwards" | "both"
        | "alternate" => {
            if lang == Less {
                &["support.constant.property-value.less"]
            } else {
                &["support.constant.property-value.css"]
            }
        }
        _ => &[],
    }
}
