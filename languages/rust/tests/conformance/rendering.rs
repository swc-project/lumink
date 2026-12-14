use crate::support;

use std::fmt::Write;
use std::ops::Range;

use lumink_core::{ColorPatch, Mode, Selector, Style, Theme, TokenizedDocument, compose, tokenize};
use lumink_language_rust::Rust;

const SOURCE: &str = include_str!("../inputs/roles.rs");
const ZED: &str = include_str!("../snapshots/zed/roles.rs.json");

fn visible_theme(underline: bool) -> Theme<'static> {
    let mut theme = support::theme();
    theme.document_style.foreground = ColorPatch::Set([42, 49, 64, 255]);
    for style in theme.styles.values_mut() {
        let ColorPatch::Set([index, ..]) = style.foreground else {
            panic!("test palette requires a foreground color");
        };
        let index = f32::from(index);
        let hue = (index * 137.507_77 % 360.0) / 60.0;
        let chroma = 0.55;
        let x = chroma * (1.0 - (hue % 2.0 - 1.0).abs());
        let rgb = match hue as u8 {
            0 => [chroma, x, 0.0],
            1 => [x, chroma, 0.0],
            2 => [0.0, chroma, x],
            3 => [0.0, x, chroma],
            4 => [x, 0.0, chroma],
            _ => [chroma, 0.0, x],
        };
        style.foreground = ColorPatch::Set([
            (255.0 * (rgb[0] + 0.12)) as u8,
            (255.0 * (rgb[1] + 0.12)) as u8,
            (255.0 * (rgb[2] + 0.12)) as u8,
            255,
        ]);
    }
    if underline {
        theme.semantic_rules.push((
            Selector::parse("*.mutable:rust").unwrap(),
            Style {
                underline: Some(true),
                ..Style::default()
            }
            .into(),
        ));
    }
    theme
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn panel(
    title: &str,
    document: &TokenizedDocument<'_>,
    theme: &Theme<'_>,
    excerpt: Range<usize>,
) -> String {
    let mut html = format!("<section><h2>{title}</h2><pre><code>");
    for span in compose(document, theme).unwrap() {
        let start = span.range.start.max(excerpt.start);
        let end = span.range.end.min(excerpt.end);
        if start >= end {
            continue;
        }
        let [red, green, blue, _] = span.style.foreground.unwrap();
        let decoration = if span.style.underline == Some(true) {
            "underline"
        } else {
            "none"
        };
        write!(html, "<span style=\"color:#{red:02x}{green:02x}{blue:02x};text-decoration:{decoration}\">{}</span>", escape(&document.source()[start..end])).unwrap();
    }
    html.push_str("</code></pre></section>");
    html
}

#[test]
fn renders_the_two_streams_with_an_explicit_mutable_theme_rule() {
    let native = tokenize(&mut Rust, SOURCE, Mode::Combined).unwrap();
    let semantic_only = tokenize(&mut Rust, SOURCE, Mode::SemanticOnly).unwrap();
    let zed = tokenize(
        &mut support::zed_language(ZED, native.semantic_tokens().to_vec()),
        SOURCE,
        Mode::Combined,
    )
    .unwrap();
    let syntax = tokenize(
        &mut support::RecordedLanguage {
            metadata: native.metadata(),
            captures: native.captures().unwrap().to_vec(),
            semantic: vec![],
        },
        SOURCE,
        Mode::Combined,
    )
    .unwrap();
    assert_eq!(native.semantic_tokens(), zed.semantic_tokens());
    assert_eq!(native.semantic_tokens(), semantic_only.semantic_tokens());

    let theme = visible_theme(true);
    let without_underline = visible_theme(false);
    let colored = support::byte_styles(&native, &theme);
    let plain = support::byte_styles(&native, &without_underline);
    assert!(colored.iter().any(|style| style.underline == Some(true)));
    assert!(plain.iter().all(|style| style.underline.is_none()));
    assert!(
        colored
            .iter()
            .zip(&plain)
            .all(|(a, b)| a.foreground == b.foreground)
    );
    let callable = SOURCE.find("function_reference =").unwrap();
    let function = SOURCE.find("= increment;").unwrap() + 2;
    assert_ne!(colored[callable].foreground, colored[function].foreground);
    assert!(colored[callable].underline.is_none());

    if let Some(directory) = std::env::var_os("LUMINK_RUST_RENDER_DIR") {
        let start = SOURCE.find("fn references(").unwrap();
        let end = SOURCE[start..].find("    let r#type").unwrap() + start;
        let excerpt = start..end;
        let mut html = String::from(
            r#"<!doctype html><html lang="en"><meta charset="utf-8"><title>Rust token streams</title><style>
body{font:14px system-ui;background:#f3f5fa;color:#253149;margin:28px}h1{font-size:26px;margin-bottom:6px}p{max-width:1000px;line-height:1.5}.grid{display:grid;grid-template-columns:1fr 1fr;gap:18px}section{background:white;border:1px solid #d8deea;border-radius:10px;overflow:auto}h2{font-size:14px;margin:0;padding:13px 16px;background:#eaf0f8}pre{font:12px/1.7 Menlo,monospace;margin:0;padding:18px;tab-size:4}footer{margin-top:15px;color:#53637b}</style><h1>Rust: function references and callable values</h1><p>Real <code>compose()</code> output from the same native semantic stream. A selected Rust theme rule adds mutable underlines; foreground colors remain unchanged. Visible colors preserve the diagnostic palette’s independent roles.</p><div class="grid">"#,
        );
        html.push_str(&panel(
            "Native syntax + native semantics",
            &native,
            &theme,
            excerpt.clone(),
        ));
        html.push_str(&support::with_reference_theme(
            visible_theme(true),
            |reference| {
                panel(
                    "Pinned Zed captures + identical semantics",
                    &zed,
                    reference,
                    excerpt.clone(),
                )
            },
        ));
        html.push_str(&panel(
            "Native syntax captures only",
            &syntax,
            &theme,
            excerpt.clone(),
        ));
        html.push_str(&panel(
            "Semantic stream only",
            &semantic_only,
            &theme,
            excerpt,
        ));
        html.push_str("</div><footer>Rust 2024 · isolated native analysis · real LSP baseline: 899 exact tokens · Zed e231594 · mutable underline is an explicit theme rule</footer></html>");
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(
            std::path::Path::new(&directory).join("rust-streams.html"),
            html,
        )
        .unwrap();
    }
}
