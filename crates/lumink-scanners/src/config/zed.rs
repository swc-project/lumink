use super::{Config, Kind, Part};

pub(super) fn zed(config: Config, part: Part) -> Option<Kind> {
    Some(match part {
        Part::SectionName => Kind::Type,
        Part::Bracket => Kind::Bracket,
        Part::Export => Kind::Keyword,
        Part::Key if config == Config::Ini => Kind::Property,
        Part::Key | Part::Variable => Kind::Variable,
        Part::Equals | Part::Dollar => Kind::Operator,
        Part::Bare if config == Config::Ini => Kind::String,
        Part::Number => Kind::Number,
        Part::Boolean => Kind::Boolean,
        Part::Bare => Kind::Constant,
        Part::String(_) | Part::Fragment => Kind::String,
        Part::Escape => Kind::Escape,
        Part::Expansion => Kind::Embedded,
        Part::OpenVariable | Part::CloseVariable => Kind::Special,
        Part::Comment(_) => Kind::Comment,
        Part::Section | Part::InterpolatedValue => return None,
        Part::OpenQuote | Part::CloseQuote | Part::CommentMarker => return None,
    })
}
