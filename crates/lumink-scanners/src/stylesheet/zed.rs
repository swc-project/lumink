//! Vocabulary from Zed's grammars/src/css and the highlight queries of
//! bajrangCoder/zed-scss (SCSS and Sass), jimliang/zed-less and
//! WMikhail/stylus-tooling. Preserve overlapping query matches in order.

use super::{Entity, Group, Kind as K, Part as P, Stylesheet, Stylesheet::*};

pub(super) fn zed(lang: Stylesheet, part: P<'_>) -> Option<K> {
    Some(match (lang, part) {
        (_, P::Comment { .. }) => K::Comment,
        (Scss, P::Directive("mixin" | "function")) => K::Definition,
        (Scss, P::Directive("use" | "include" | "forward" | "import")) => K::ImportControl,
        (Scss, P::Directive("if" | "else")) => K::Conditional,
        (Scss, P::Directive("for" | "while" | "each") | P::Logic("from" | "through" | "in")) => {
            K::Repeat
        }
        (Scss, P::Directive("return")) => K::Return,
        (Less, P::Directive("import")) => K::Import,
        (Sass, P::MediaType | P::Logic(_)) => K::Keyword,
        (_, P::Directive(_) | P::Flag(_) | P::KeyframeOffset | P::Control(_)) => K::Keyword,
        (Less, P::Logic(_)) | (Less | Scss, P::Comparison) => K::Operator,
        (_, P::Logic(_)) => K::KeywordOperator,

        // CSS and SCSS query the same pseudo-class node in opposite orders.
        (Css, P::Name(Entity::Pseudo)) | (Scss, P::Pseudo(Entity::Pseudo)) => K::Class,
        (Css, P::Pseudo(_)) | (Scss, P::Name(Entity::Pseudo) | P::Pseudo(Entity::Element)) => {
            K::Pseudo
        }
        (Css | Scss, P::Name(Entity::Element)) => K::Tag,
        (Css | Scss, P::Name(Entity::Id)) => K::Id,
        (Css | Scss, P::Name(_)) => K::Class,
        (Sass, P::Name(_)) => K::Type,
        (Stylus, P::Entity(Entity::Pseudo | Entity::Element, _)) => K::Attribute,
        (Stylus, P::Entity(_, _)) => K::Type,
        (Less, P::Entity(_, _) | P::Name(Entity::Class | Entity::Pseudo | Entity::Element)) => {
            K::Tag
        }
        (Less, P::Marker) => K::Variable,
        (Less, P::Universal) => K::Punctuation,
        (Sass | Stylus, P::Parent) => K::Special,
        (_, P::Tag | P::Parent | P::Universal) => K::Tag,
        (_, P::Attribute) => K::Attribute,
        (
            _,
            P::ValueSlash
            | P::Operator
            | P::Combinator
            | P::AttributeOperator
            | P::UniversalOperator,
        ) => K::Operator,

        (Less, P::Binding) => K::Property,
        (Scss, P::Variable | P::Binding | P::Parameter) => K::Member,
        (Stylus, P::VariableName) => K::Variable,
        (Stylus, P::Keyframe) => K::Label,
        (Stylus, P::Parameter) => K::Parameter,
        (_, P::Variable | P::Binding | P::Parameter) => K::Variable,
        (Css | Scss, P::CustomVariable) => K::Variable,
        (_, P::Feature | P::Property(_) | P::CustomProperty) => K::Property,
        (_, P::Function(_) | P::Mixin(_)) => K::Function,
        (Stylus, P::FunctionName(name)) if stylus_builtin(name) => K::BuiltinFunction,
        (_, P::Module) => K::Module,
        (Scss, P::Literal("true" | "false")) => K::Boolean,
        (Stylus, P::Literal("true" | "false" | "null")) => K::Builtin,
        (Stylus, P::Literal(_)) => K::Variable,
        (Less | Sass, P::Literal(_)) => return None,
        (
            _,
            P::GradientOperator
            | P::ColorMixIn
            | P::Literal(_)
            | P::Keyframe
            | P::MediaType
            | P::MapKey
            | P::RawArgument
            | P::CustomReference,
        ) => K::Builtin,
        (_, P::String(_)) => K::String,
        (Scss, P::Hash) => K::Special,
        (Scss, P::Hex) => K::SpecialString,
        (Scss, P::Color) => return None,
        (_, P::Color) => K::SpecialString,
        (Scss, P::Interpolation) => K::Embedded,
        (Scss | Sass | Stylus, P::InterpolationStart | P::InterpolationEnd) => K::Special,
        (Stylus, P::Magnitude) => K::Number,
        (Stylus, P::Number) => return None,
        (Less, P::Integer) => K::Constant,
        (_, P::Number) => K::Number,
        (Css | Scss, P::Unit(_)) => K::Unit,
        (Stylus, P::UnitType) => K::Type,
        (Stylus, P::Unit(_)) => K::BuiltinType,
        (_, P::Unit(_)) => K::Type,

        (Less, P::Group(Group::Function | Group::Arguments)) => K::Parameter,
        (Less, _) | (Stylus, P::Marker) => return None,
        (_, P::ParameterComma | P::MapSeparator) => K::Delimiter,
        (_, P::Marker | P::Separator | P::Comma | P::Terminator | P::RuleEnd | P::Dot) => {
            K::Delimiter
        }
        (
            _,
            P::BlockStart(_) | P::BlockEnd(_) | P::Open(_) | P::Close(_) | P::InterpolationBrace,
        ) => K::Bracket,
        _ => return None,
    })
}

fn stylus_builtin(name: &str) -> bool {
    matches!(
        name,
        "darken" | "lighten" | "saturate" | "desaturate" | "adjust-hue" | "complement"
        | "invert" | "mix" | "tint" | "shade" | "luminosity" | "contrast" | "alpha"
        | "red" | "green" | "blue" | "unit" | "lookup" | "define" | "operate"
        | "match" | "replace" | "split" | "join" | "push" | "pop" | "shift" | "unshift"
        | "slice" | "length" | "warn" | "error" | "image-size" | "embedurl" | "json"
        | "selector" | "selector-exists" | "prefix-classes" | "use" | "blur" | "brightness"
        | "drop-shadow" | "grayscale" | "hue-rotate" | "opacity" | "sepia"
        // CSS functions also have their own built-in capture.
        | "calc" | "clamp" | "env" | "hsl" | "hsla" | "linear-gradient" | "max" | "min"
        | "radial-gradient" | "rgb" | "rgba" | "url" | "var"
    )
}
