use crate::support;
use lumink_core::{Mode, Selector, Style, tokenize};
use lumink_language_rust::Rust;

const SOURCE: &str = include_str!("../inputs/roles.rs");

#[test]
fn mutable_underlines_preserve_distinct_colors_for_callables_and_functions() {
    let document = tokenize(&mut Rust, SOURCE, Mode::Combined).unwrap();
    let mut theme = support::theme();
    let plain = support::byte_styles(&document, &theme);
    theme.semantic_rules.push((
        Selector::parse("*.mutable:rust").unwrap(),
        Style {
            underline: Some(true),
            ..Style::default()
        }
        .into(),
    ));
    let styled = support::byte_styles(&document, &theme);
    assert!(plain.iter().all(|style| style.underline.is_none()));
    assert!(
        styled
            .iter()
            .zip(&plain)
            .all(|(a, b)| a.foreground == b.foreground)
    );

    let mutable = SOURCE.find("record: ByteRecord").unwrap();
    let callable = SOURCE.find("function_reference =").unwrap();
    let function = SOURCE.find("increment;").unwrap();
    assert_eq!(styled[mutable].underline, Some(true));
    assert!(styled[callable].underline.is_none());
    assert_ne!(styled[callable].foreground, styled[function].foreground);
}
