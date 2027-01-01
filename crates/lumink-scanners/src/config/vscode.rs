use super::{Config, Part, Quote, Scopes};

pub(super) fn root(config: Config) -> Scopes {
    match config {
        Config::Ini => &["source.ini"],
        Config::Dotenv => &["source.dotenv"],
    }
}

pub(super) fn vscode(config: Config, part: Part) -> Scopes {
    match config {
        Config::Ini => ini(part),
        Config::Dotenv => dotenv(part),
    }
}

fn ini(part: Part) -> Scopes {
    match part {
        Part::Section => &["entity.name.section.group-title.ini"],
        Part::Bracket => &["punctuation.definition.entity.ini"],
        Part::Key => &["keyword.other.definition.ini"],
        Part::Equals => &["punctuation.separator.key-value.ini"],
        Part::String(Quote::Single) => &["string.quoted.single.ini"],
        Part::String(Quote::Double) => &["string.quoted.double.ini"],
        Part::OpenQuote => &["punctuation.definition.string.begin.ini"],
        Part::CloseQuote => &["punctuation.definition.string.end.ini"],
        Part::Escape => &["constant.character.escape.ini"],
        Part::Comment(b';') => &["comment.line.semicolon.ini"],
        Part::Comment(_) => &["comment.line.number-sign.ini"],
        Part::CommentMarker => &["punctuation.definition.comment.ini"],
        _ => &[],
    }
}

fn dotenv(part: Part) -> Scopes {
    match part {
        Part::Export => &["keyword.key.export.dotenv"],
        Part::Key => &["variable.key.dotenv"],
        Part::Equals => &["keyword.operator.assignment.dotenv"],
        Part::Number => &["constant.numeric.dotenv"],
        Part::Bare | Part::Boolean | Part::InterpolatedValue => &["property.value.dotenv"],
        Part::String(Quote::Single) => &["property.value.dotenv", "string.quoted.single.dotenv"],
        Part::String(Quote::Double) => &["property.value.dotenv", "string.quoted.double.dotenv"],
        Part::Escape => &["constant.character.escape.dotenv"],
        Part::OpenVariable => &["keyword.interpolation.begin.dotenv"],
        Part::Variable => &["variable.interpolation.dotenv"],
        Part::CloseVariable => &["keyword.interpolation.end.dotenv"],
        Part::Comment(_) => &["comment.line.dotenv"],
        _ => &[],
    }
}

#[cfg(debug_assertions)]
#[test]
fn every_input_prefix_emits_ordered_and_nested_parts() {
    use super::{Span, scan};
    use lumink_core::VscodeSyntaxBuilder;

    for (config, source) in [
        (Config::Ini, "[服务] ; web\r\nkey=\"a\\\"b\"# note"),
        (Config::Dotenv, "export K=${A}${B}\r\nX=\"\\$${C}$D\"# end"),
    ] {
        for end in source.char_indices().map(|(i, _)| i).chain([source.len()]) {
            let prefix = &source[..end];
            let mut builder = VscodeSyntaxBuilder::new();
            // Let the builder validate even parts the projection normally
            // skips, such as section names and whole interpolations.
            scan::document(config, Span::new(prefix), |_, range| {
                builder.push_layer((range.start as u32..range.end as u32).into(), &["part"]);
            });
            builder
                .finish(prefix)
                .unwrap_or_else(|error| panic!("{config:?} {prefix:?}: {error}"));
        }
    }
}
