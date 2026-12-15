use std::fmt::Write;

use swc_next_simd::prelude::{SimdPartialEq, SimdPartialOrd, mask8x16, u8x16};

use super::{ColorCache, StyledDocument, text::EscapedText};
use crate::Style;

/// Render terminal truecolor and SGR attributes. ANSI colors use the RGB
/// channels of each color. Source control characters other than tabs and line
/// endings are replaced so source text cannot inject terminal commands.
#[must_use]
pub fn render_ansi(document: &StyledDocument<'_>) -> String {
    let mut ansi = String::with_capacity(document.source.len());
    let mut previous = Style::default();
    let mut colors = ColorCache::default();
    let mut text = EscapedText::new(document.source, controls);
    for span in &document.spans {
        let style = span.style;
        transition(&mut ansi, previous, style, &mut colors);
        text.write(&mut ansi, &span.range, escape_text);
        previous = style;
    }
    if previous.foreground.is_some()
        || previous.background.is_some()
        || [
            previous.bold,
            previous.italic,
            previous.underline,
            previous.strikethrough,
        ]
        .contains(&Some(true))
    {
        ansi.push_str("\x1b[0m");
    }
    ansi
}

// C1 controls (U+0080 through U+009F) start with 0xC2 in UTF-8.
// The character check keeps printable characters with the same lead byte.
fn controls(bytes: u8x16) -> mask8x16 {
    (bytes.simd_lt(u8x16::splat(0x20))
        & bytes.simd_ne(u8x16::splat(b'\t'))
        & bytes.simd_ne(u8x16::splat(b'\n'))
        & bytes.simd_ne(u8x16::splat(b'\r')))
        | bytes.simd_eq(u8x16::splat(0x7f))
        | bytes.simd_eq(u8x16::splat(0xc2))
}

#[inline(never)]
fn escape_text(ansi: &mut String, text: &str) {
    for ch in text.chars() {
        ansi.push(if ch.is_control() && !matches!(ch, '\t' | '\r' | '\n') {
            '\u{fffd}'
        } else {
            ch
        });
    }
}

fn transition(ansi: &mut String, previous: Style, next: Style, colors: &mut ColorCache<[u8; 3]>) {
    let start = ansi.len();
    ansi.push_str("\x1b[");
    let rgb = |[r, g, b, _]: [u8; 4]| [r, g, b];
    for (old, new, set, reset) in [
        (previous.foreground, next.foreground, "38;2;", "39;"),
        (previous.background, next.background, "48;2;", "49;"),
    ] {
        let next_rgb = new.map(rgb);
        if old.map(rgb) == next_rgb {
            continue;
        }
        if let Some(color @ [r, g, b]) = next_rgb {
            ansi.push_str(set);
            // The final separator may become 'm'. Cache just the RGB text
            // shared by foreground and background parameters.
            colors.append(ansi, color, color, |out| {
                write!(out, "{r};{g};{b}").unwrap();
            });
            ansi.push(';');
        } else {
            ansi.push_str(reset);
        }
    }
    for (old, new, on, off) in [
        (previous.bold, next.bold, "1;", "22;"),
        (previous.italic, next.italic, "3;", "23;"),
        (previous.underline, next.underline, "4;", "24;"),
        (previous.strikethrough, next.strikethrough, "9;", "29;"),
    ] {
        if (old == Some(true)) != (new == Some(true)) {
            ansi.push_str(if new == Some(true) { on } else { off });
        }
    }
    if ansi.ends_with(';') {
        ansi.pop();
        ansi.push('m');
    } else {
        ansi.truncate(start);
    }
}
