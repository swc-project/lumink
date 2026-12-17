use std::{fmt::Write, ops::Range};

use swc_next_simd::prelude::{SimdPartialEq, SimdPartialOrd, mask8x16, u8x16};

use super::{ColorCache, StyledDocument, text::EscapedText};
use crate::{PreparedTheme, Style, TokenizedDocument, compose::visit_styles};

/// Render terminal truecolor and SGR attributes. ANSI colors use the RGB
/// channels of each color. Source control characters other than tabs and line
/// endings are replaced so source text cannot inject terminal commands.
#[must_use]
pub fn render_ansi(document: &StyledDocument<'_>) -> String {
    let mut output = Ansi::new(document.source);
    for span in &document.spans {
        output.write(&span.range, span.style);
    }
    output.finish()
}

pub(crate) fn ansi_from_tokens(
    document: &TokenizedDocument<'_>,
    theme: &PreparedTheme<'_>,
) -> String {
    let mut output = Ansi::new(document.source());
    visit_styles(document, theme, theme.base_style, |range, style| {
        output.write(&range, style)
    });
    output.finish()
}

struct Ansi<'a> {
    output: String,
    text: EscapedText<'a, fn(u8x16) -> mask8x16>,
    previous: Style,
    colors: ColorCache<[u8; 3]>,
}

impl<'a> Ansi<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            output: String::with_capacity(source.len()),
            text: EscapedText::new(source, controls),
            previous: Style::default(),
            colors: ColorCache::default(),
        }
    }

    fn write(&mut self, range: &Range<usize>, style: Style) {
        transition(&mut self.output, self.previous, style, &mut self.colors);
        self.text.write(&mut self.output, range, escape_text);
        self.previous = style;
    }

    fn finish(mut self) -> String {
        let previous = self.previous;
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
            self.output.push_str("\x1b[0m");
        }
        self.output
    }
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
