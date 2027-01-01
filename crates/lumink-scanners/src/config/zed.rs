use super::{Config, Kind, Part};

pub(super) fn zed(config: Config, part: Part) -> Option<Kind> {
    Some(match part {
        Part::SectionName => Kind::Type,
        Part::Bracket => Kind::Bracket,
        Part::Export => Kind::Keyword,
        Part::Key if config == Config::Ini => Kind::Property,
        Part::Key => Kind::Variable,
        Part::Equals => Kind::Operator,
        Part::Number | Part::Boolean | Part::Bare if config == Config::Ini => Kind::String,
        Part::Number => Kind::Number,
        Part::Boolean => Kind::Boolean,
        Part::Bare => Kind::Constant,
        Part::String(_) => Kind::String,
        Part::Escape | Part::Interpolation => Kind::Escape,
        Part::Comment(_) => Kind::Comment,
        Part::Section | Part::OpenVariable | Part::Variable | Part::CloseVariable => return None,
        Part::OpenQuote | Part::CloseQuote | Part::CommentMarker => return None,
    })
}
