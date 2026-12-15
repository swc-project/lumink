//! The independent query is pinned and executed separately from the native adapter.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::convert::Infallible;

use lumink_core::{
    ByteRange, Capture, CaptureId, Language, LanguageMetadata, Mode, SemanticToken, Style, Theme,
    TokenStreams, compose, tokenize,
};
use lumink_language_go::Go;

use lumink_test_support::palette;

type NamedCapture = (u32, u32, &'static str);
type ParserError = (usize, usize, &'static str, bool);
type StyleChange = (usize, usize, &'static str, &'static str);

const EXTRA_ROLES: &[&str] = &["function.call", "function.method.call", "preproc"];

fn zed_captures(source: &str, raw: &str, expected_errors: &[ParserError]) -> Vec<Capture> {
    let reference: serde_json::Value = serde_json::from_str(raw).unwrap();
    assert_eq!(
        reference["source_sha256"],
        lumink_test_support::fixtures::sha256(source)
    );
    let errors: Vec<_> = reference["parse_errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|error| {
            (
                error[0].as_u64().unwrap() as usize,
                error[1].as_u64().unwrap() as usize,
                error[2].as_str().unwrap(),
                error[3].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(errors, expected_errors, "Zed grammar boundary changed");
    let metadata = Go.metadata();
    reference["captures"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .map(|(sequence, capture)| {
            assert_eq!(capture["sequence"], sequence);
            let start = u32::try_from(capture["start"].as_u64().unwrap()).unwrap();
            let end = u32::try_from(capture["end"].as_u64().unwrap()).unwrap();
            assert_eq!(
                &source[start as usize..end as usize],
                capture["text"].as_str().unwrap()
            );
            let name = capture["capture"].as_str().unwrap();
            let kind = metadata
                .capture_names
                .iter()
                .position(|&key| key == name)
                .unwrap();
            Capture {
                range: ByteRange { start, end },
                kind: CaptureId(kind as u32),
            }
        })
        .collect()
}

fn named_captures(captures: &[Capture]) -> Vec<NamedCapture> {
    let metadata = Go.metadata();
    let mut named: Vec<_> = captures
        .iter()
        .map(|capture| {
            (
                capture.range.start,
                capture.range.end,
                metadata.capture_names[capture.kind.0 as usize],
            )
        })
        .collect();
    named.sort_unstable();
    named
}

fn capture_differences(
    actual: &[NamedCapture],
    reference: &[NamedCapture],
) -> (Vec<NamedCapture>, Vec<NamedCapture>) {
    let (mut additions, mut removals) = (Vec::new(), Vec::new());
    let (mut actual, mut reference) = (actual.iter().peekable(), reference.iter().peekable());
    while let (Some(&left), Some(&right)) = (actual.peek(), reference.peek()) {
        match left.cmp(right) {
            Ordering::Less => additions.push(*actual.next().unwrap()),
            Ordering::Greater => removals.push(*reference.next().unwrap()),
            Ordering::Equal => {
                actual.next();
                reference.next();
            }
        }
    }
    additions.extend(actual.copied());
    removals.extend(reference.copied());
    (additions, removals)
}

fn diagnostic_theme() -> Theme<'static> {
    let mut syntax: BTreeMap<_, _> = palette::SYNTAX_KEYS
        .iter()
        .map(|&name| (name, palette::style(name)))
        .collect();
    // Keep every shared palette role distinct, including the Go-specific additions.
    for (index, &name) in EXTRA_ROLES.iter().enumerate() {
        syntax.insert(
            name,
            Style {
                foreground: Some([200 + index as u8, 0, 0, 255]),
                ..Style::default()
            },
        );
    }
    Theme {
        document_style: palette::style("base").into(),
        styles: syntax
            .into_iter()
            .map(|(name, style)| (name, style.into()))
            .collect(),
        ..Theme::default()
    }
}

struct Reference<'a> {
    captures: &'a [Capture],
    semantic: &'a [SemanticToken],
}

impl Language for Reference<'_> {
    type Error = Infallible;

    fn metadata(&self) -> &'static LanguageMetadata {
        Go.metadata()
    }

    fn collect_tokens(&mut self, _: &str, _: Mode) -> Result<TokenStreams, Self::Error> {
        Ok(TokenStreams::Zed {
            captures: self.captures.to_vec(),
            semantic: self.semantic.to_vec(),
        })
    }
}

fn rendered_roles(
    source: &str,
    captures: &[Capture],
    semantic: &[SemanticToken],
) -> Vec<&'static str> {
    let theme = diagnostic_theme();
    let document = tokenize(
        &mut Reference { captures, semantic },
        source,
        Mode::Combined,
    )
    .unwrap();
    let mut roles = vec!["base"; source.len()];
    for span in compose(&document, &theme).unwrap() {
        let color = span.style.foreground.unwrap()[0] as usize;
        let role = match color {
            0 => "base",
            200.. => EXTRA_ROLES[color - 200],
            _ => palette::SYNTAX_KEYS[color - 1],
        };
        roles[span.range].fill(role);
    }
    roles
}

fn style_differences(
    source: &str,
    actual: &[Capture],
    expected: &[Capture],
    semantic: &[SemanticToken],
) -> Vec<StyleChange> {
    let actual = rendered_roles(source, actual, semantic);
    let expected = rendered_roles(source, expected, semantic);
    let mut differences: Vec<StyleChange> = Vec::new();
    for (byte, (&actual, &expected)) in actual.iter().zip(&expected).enumerate() {
        if actual == expected {
            continue;
        }
        if let Some(previous) = differences.last_mut()
            && previous.1 == byte
            && previous.2 == actual
            && previous.3 == expected
        {
            previous.1 += 1;
        } else {
            differences.push((byte, byte + 1, actual, expected));
        }
    }
    differences
}

#[test]
fn every_native_capture_and_composed_style_is_compared_to_zed() {
    use lumink_test_support::fixtures::{assert_report, inputs};
    use std::fmt::Write;
    let manifest = env!("CARGO_MANIFEST_DIR");
    let mut raw = String::new();
    let mut styles = String::new();
    for input in inputs(manifest, "", &["go"])
        .into_iter()
        .chain(inputs(manifest, "zed", &["go"]))
    {
        let name = std::path::Path::new(&input.name)
            .file_stem()
            .unwrap()
            .to_str()
            .unwrap();
        let source = input.source.as_str();
        let errors: &[ParserError] = if name == "modern" {
            &[(191, 193, "ERROR", false)]
        } else {
            &[]
        };
        let reference = zed_captures(source, &input.read("zed", "json"), errors);
        if name == "modern" {
            assert_eq!(&source[191..193], "42");
            assert!(named_captures(&reference).contains(&(191, 193, "number")));
        }
        let actual = tokenize(&mut Go, source, Mode::Combined).unwrap();
        let native = actual.captures().unwrap();
        let (added, removed) =
            capture_differences(&named_captures(native), &named_captures(&reference));
        for (sign, rows) in [("+", added), ("-", removed)] {
            for (start, end, role) in rows {
                writeln!(raw, "{name}\t{sign}\t{start}\t{end}\t{role}").unwrap();
            }
        }
        for (layer, tokens) in [("syntax", &[][..]), ("combined", actual.semantic_tokens())] {
            for (start, end, ours, zed) in style_differences(source, native, &reference, tokens) {
                writeln!(styles, "{name}\t{layer}\t{start}\t{end}\t{ours}\t{zed}").unwrap();
            }
        }
    }
    assert_report(manifest, "zed-reviewed.raw.tsv", &raw);
    assert_report(manifest, "zed-reviewed.styles.tsv", &styles);
}

#[test]
fn generic_methods_match_zed_after_the_complete_semantic_overlay() {
    for (source, raw) in [
        (
            include_str!("../inputs/compat-generic-method.go"),
            include_str!("../snapshots/zed/compat-generic-method.go.json"),
        ),
        (
            include_str!("../inputs/substitution-63.go"),
            include_str!("../snapshots/zed/substitution-63.go.json"),
        ),
        (
            include_str!("../inputs/substitution-64.go"),
            include_str!("../snapshots/zed/substitution-64.go.json"),
        ),
    ] {
        let actual = tokenize(&mut Go, source, Mode::Combined).unwrap();
        let reference = zed_captures(source, raw, &[]);
        assert_eq!(
            style_differences(
                source,
                actual.captures().unwrap(),
                &reference,
                actual.semantic_tokens(),
            ),
            vec![]
        );
    }
}

#[test]
fn unicode_and_crlf_ranges_match_the_pinned_query() {
    let source = include_str!("../inputs/zed/unicode-query.go");
    let actual = tokenize(&mut Go, source, Mode::Combined).unwrap();
    let reference = zed_captures(
        source,
        include_str!("../snapshots/zed/zed/unicode-query.go.json"),
        &[],
    );
    assert_eq!(
        named_captures(actual.captures().unwrap()),
        named_captures(&reference)
    );
    assert_eq!(
        style_differences(source, actual.captures().unwrap(), &reference, &[]),
        vec![]
    );
    assert_eq!(
        style_differences(
            source,
            actual.captures().unwrap(),
            &reference,
            actual.semantic_tokens()
        ),
        vec![]
    );
    for capture in actual.captures().unwrap() {
        assert!(source.is_char_boundary(capture.range.start as usize));
        assert!(source.is_char_boundary(capture.range.end as usize));
    }
}
