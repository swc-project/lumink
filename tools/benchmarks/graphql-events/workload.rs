//! Identical inputs and parser sink for wall time and instruction counts.

use std::{fmt::Write, hint::black_box};

use super::{Event, EventKind, Style, Theme, VscodeSelector, parser};

pub(super) fn synthetic_sdl() -> String {
    let mut large = String::new();
    for i in 0..2000 {
        writeln!(&mut large, "# generated field group {i}\n\"\"\"Object description {i}\"\"\"\ntype Type{i} {{ name: String!, children(limit: Int = 10): [Type{i}!]! }}").unwrap();
    }
    assert_eq!(large.len(), 259_560);
    large
}

pub(super) fn vscode_theme() -> Theme<'static> {
    let selectors = [
        "comment",
        "string",
        "keyword",
        "variable",
        "constant",
        "support.type",
        "entity.name",
        "punctuation",
        "meta.arguments variable.parameter",
    ];
    let rules = selectors.into_iter().enumerate().map(|(i, key)| {
        let style = Style {
            foreground: Some([40, 20 * i as u8, 200, 255]),
            ..Style::default()
        };
        (VscodeSelector::parse(key).unwrap(), style.into())
    });
    Theme {
        vscode_syntax: Some(rules.collect()),
        ..Theme::default()
    }
}

pub(super) fn parse_events(source: &str) -> usize {
    let mut errors = 0;
    let mut checksum = 0u64;
    parser::parse(source, &mut |event: Event| {
        let role = match event.kind {
            EventKind::Token { kind, owner } => kind as u64 + owner.kind as u64,
            EventKind::Start(_) => 1,
            EventKind::End(_) => 2,
            EventKind::Error(_) => {
                errors += 1;
                0
            }
        };
        checksum = checksum.wrapping_add(role + u64::from(event.range.start ^ event.range.end));
    })
    .unwrap();
    black_box(checksum);
    errors
}
