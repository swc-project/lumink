//! Editor queries in languages/*/highlights.scm (blob IDs):
//! ArcherHume/jinja2-support 2059cba4, YussufSassi/zed-twig b32307f4,
//! stormwarning/zed-nunjucks 9cc52a21, joshuadavidthomas/zed-django f2599f26.
//! HTML always uses the shared host's vocabulary.

use super::*;

pub(super) fn zed(lang: JinjaFamily, part: Part<'_>) -> Option<Kind> {
    Some(match part {
        Part::Html(f) => return f.zed(),
        Part::BlockComment | Part::InlineComment => Kind::Comment,
        Part::Spell => Kind::Spell,
        Part::Section(Section::Comment) if lang != Jinja => Kind::Comment,
        Part::Marker(Section::Comment, _) | Part::CommentText => {
            return (lang == Jinja).then_some(Kind::Comment);
        }
        Part::Marker(..) if lang == Twig => Kind::TagDelimiter,
        Part::Marker(..) | Part::TrimmedMarker => Kind::Special,
        Part::Tag(tag) => match (lang, tag) {
            (Django, _) => Kind::Builtin,
            (Twig, "if" | "elseif" | "else" | "endif") => Kind::TwigConditional,
            (Twig, "for" | "endfor") => Kind::TwigRepeat,
            (Twig, "set") => Kind::Keyword,
            (Twig, _) => Kind::Tag,
            (
                Nunjucks,
                "switch" | "case" | "default" | "endswitch" | "if" | "elif" | "elseif" | "else"
                | "endif",
            ) => Kind::Conditional,
            (Nunjucks, "for" | "endfor" | "asyncEach" | "asyncAll" | "endall" | "endeach") => {
                Kind::Repeat
            }
            (Nunjucks, "extends" | "import" | "include" | "from") => Kind::Import,
            _ => Kind::Keyword,
        },
        Part::Name(role, _) | Part::Path(role) => match (lang, role) {
            (Twig | Nunjucks, Name::Call | Name::Filter) => Kind::Call,
            (Twig, Name::Macro) => Kind::TwigMethod,
            (Twig, Name::Parameter) => Kind::BareParameter,
            (Twig, Name::Boolean | Name::Null) => Kind::BuiltinConstant,
            (Twig, Name::Attribute) => Kind::Attribute,
            (Twig, Name::Logical | Name::Comparison | Name::Bitwise) => Kind::Operator,
            (Django, Name::Logical) => Kind::Keyword,
            (Nunjucks, Name::Null) => Kind::Constant,
            (Nunjucks, Name::Attribute) => Kind::BuiltinAttribute,
            (Nunjucks, Name::Import) => Kind::Import,
            (Nunjucks, Name::ForIn) => Kind::Repeat,
            (_, Name::ForIn) => Kind::Keyword,
            (Nunjucks, Name::Keyword) => Kind::Conditional,
            (Jinja, Name::Block) | (_, Name::Macro | Name::Call | Name::Filter) => Kind::Function,
            (_, Name::Test) => Kind::Builtin,
            (_, Name::Key) => Kind::Property,
            (_, Name::Argument) => Kind::SpecialString,
            (_, Name::Boolean) => Kind::Boolean,
            (_, Name::Null) => Kind::BuiltinConstant,
            (_, Name::Logical | Name::Comparison) => Kind::KeywordOperator,
            (_, Name::Attribute | Name::Import | Name::Keyword) => Kind::Keyword,
            _ => Kind::Variable,
        },
        Part::Number(true) if lang == Nunjucks => Kind::Float,
        Part::Number(_) => Kind::Number,
        Part::String(_) => Kind::String,
        Part::TemplateName | Part::QuotedArgument => Kind::SpecialString,
        Part::Regex => Kind::Regex,
        Part::Bracket(Group::Interpolation, _) => Kind::Delimiter,
        Part::Bracket(..) => Kind::Bracket,
        Part::Pipe if lang == Django => Kind::Delimiter,
        Part::Pipe if lang == Twig => return None,
        Part::PathDot if lang == Twig => Kind::Delimiter,
        Part::Pipe => Kind::Operator,
        Part::Operator("?" | ":") if lang == Twig => Kind::Delimiter,
        Part::Operator(_) => Kind::Operator,
        Part::Assign if lang == Nunjucks => Kind::Operator,
        Part::Dot | Part::Comma | Part::Colon | Part::Assign => Kind::Delimiter,
        _ => return None,
    })
}
