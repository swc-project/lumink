use std::ops::Range;

use swc_next_simd::prelude::{SimdPartialEq, mask8x16, u8x16};

use super::{StyledDocument, text::EscapedText};
use crate::Style;

/// Render an embeddable HTML fragment. The document background covers the
/// entire code block. RGBA colors retain their alpha channel.
#[must_use]
pub fn render_html(document: &StyledDocument<'_>) -> String {
    let mut html = String::with_capacity(document.source.len());
    html.push_str("<pre");
    // CSS decorations propagate through descendants, even when a child sets
    // text-decoration:none. Apply them to the final runs so they can be cleared.
    let base = Style {
        underline: None,
        strikethrough: None,
        ..document.base
    };
    write_style(&mut html, base, Style::default());
    html.push_str("><code>");
    let mut tags = SpanTags::default();
    let mut text = EscapedText::new(document.source, escapes);
    for span in &document.spans {
        let wrapped = tags.open(&mut html, span.style, base);
        text.write(&mut html, &span.range, escape_text);
        if wrapped {
            html.push_str("</span>");
        }
    }
    html.push_str("</code></pre>");
    html
}

// Reuse opening tags already in this fragment. Ranges survive reallocations
// and the inherited style is constant for the entire document.
#[derive(Default)]
struct SpanTags {
    slots: [Option<(Style, Range<usize>)>; 16],
}

impl SpanTags {
    fn open(&mut self, html: &mut String, style: Style, base: Style) -> bool {
        if style == base {
            return false;
        }

        // Foreground selects a slot, but only the full style identifies a tag.
        let [r, g, b, _] = style.foreground.unwrap_or_default();
        let slot = &mut self.slots[usize::from(r ^ g ^ b) % self.slots.len()];
        if let Some((cached, range)) = slot
            && *cached == style
        {
            html.extend_from_within(range.clone());
            return true;
        }

        let start = html.len();
        html.push_str("<span");
        if !write_style(html, style, base) {
            html.truncate(start);
            return false;
        }
        html.push('>');
        *slot = Some((style, start..html.len()));
        true
    }
}

fn write_style(html: &mut String, style: Style, inherited: Style) -> bool {
    let start = html.len();
    html.push_str(" style=\"");
    let properties = html.len();
    for (name, color, base) in [
        ("color", style.foreground, inherited.foreground),
        ("background-color", style.background, inherited.background),
    ] {
        if let Some(color) = color.filter(|_| color != base) {
            html.push_str(name);
            html.push_str(":#");
            write_color(html, color);
            html.push(';');
        }
    }
    if style.bold != inherited.bold {
        html.push_str(if style.bold == Some(true) {
            "font-weight:bold;"
        } else {
            "font-weight:normal;"
        });
    }
    if style.italic != inherited.italic {
        html.push_str(if style.italic == Some(true) {
            "font-style:italic;"
        } else {
            "font-style:normal;"
        });
    }
    match (
        style.underline == Some(true),
        style.strikethrough == Some(true),
    ) {
        (true, true) => html.push_str("text-decoration-line:underline line-through;"),
        (true, false) => html.push_str("text-decoration-line:underline;"),
        (false, true) => html.push_str("text-decoration-line:line-through;"),
        (false, false) => {}
    }
    if html.len() == properties {
        html.truncate(start);
        false
    } else {
        html.push('"');
        true
    }
}

fn write_color(html: &mut String, rgba: [u8; 4]) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let len = if rgba[3] == 255 { 3 } else { 4 };
    for &channel in &rgba[..len] {
        html.push(HEX[usize::from(channel >> 4)] as char);
        html.push(HEX[usize::from(channel & 0x0f)] as char);
    }
}

fn escapes(bytes: u8x16) -> mask8x16 {
    bytes.simd_eq(u8x16::splat(b'&'))
        | bytes.simd_eq(u8x16::splat(b'<'))
        | bytes.simd_eq(u8x16::splat(b'>'))
        | bytes.simd_eq(u8x16::splat(b'\r'))
        | bytes.simd_eq(u8x16::splat(0))
}

fn escape_text(html: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            '\r' => html.push_str("&#13;"),
            '\0' => html.push('\u{fffd}'),
            _ => html.push(ch),
        }
    }
}
