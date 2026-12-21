use std::ops::Range;

use swc_next_simd::prelude::{SimdPartialEq, mask8x16, u8x16};

use super::{ColorCache, StyledDocument, text::EscapedText};
use crate::{
    PreparedTheme, Style, TokenizedDocument,
    compose::{COMMON_STYLES, Palette, span_count_hint},
};

/// Render an embeddable HTML fragment. The document background covers the
/// entire code block. RGBA colors retain their alpha channel.
#[must_use]
pub fn render_html(document: &StyledDocument<'_>) -> String {
    let base = inherited_style(document.base);
    let mut html = Html::new(document.source, base, document.spans.len(), escapes);
    let mut tags = ColorCache::default();
    for span in &document.spans {
        html.styled(&span.range, span.style, base, &mut tags);
    }
    html.finish()
}

/// Prepare tags lazily so highlighting for other targets costs no tag storage.
#[derive(Default)]
pub(crate) struct HtmlRenderer {
    tags: Option<Box<Tags>>,
}

impl HtmlRenderer {
    pub(crate) fn render(
        &mut self,
        document: &TokenizedDocument<'_>,
        theme: &PreparedTheme<'_>,
    ) -> String {
        let tags = self.tags.get_or_insert_with(|| Box::new(Tags::new(theme)));
        let count = span_count_hint(document);
        let mut html = Html::new(document.source(), tags.inherited, count, escapes);
        tags.palette.visit(document, theme, |range, id, styles| {
            if id >= tags.open.len() {
                append_tags(&mut tags.open, styles, tags.inherited);
            }
            html.tagged(&range, &tags.open[id]);
        });
        // Scope prefixes and semantic overlays can introduce new styles
        // between calls. Bound how many of their tags remain resident.
        if tags.palette.styles.len() > COMMON_STYLES.max(theme.captures.palette.styles.len()) {
            self.tags = None;
        }
        html.finish()
    }
}

fn append_tags(open: &mut Vec<String>, styles: &[Style], inherited: Style) {
    for &style in &styles[open.len()..] {
        let mut tag = String::new();
        if style != inherited {
            open_span(&mut tag, style, inherited);
        }
        open.push(tag);
    }
}

struct Tags {
    inherited: Style,
    palette: Palette,
    open: Vec<String>,
}

impl Tags {
    fn new(theme: &PreparedTheme<'_>) -> Self {
        let inherited = inherited_style(theme.base_style);
        let palette = theme.captures.palette.clone();
        let mut open = vec![];
        append_tags(&mut open, &palette.styles, inherited);
        Self {
            inherited,
            palette,
            open,
        }
    }
}

fn inherited_style(base: Style) -> Style {
    // CSS decorations propagate through descendants, even when a child sets
    // text-decoration:none. Apply them to the final runs so they can be cleared.
    Style {
        underline: None,
        strikethrough: None,
        ..base
    }
}

struct Html<'a, F> {
    output: String,
    text: EscapedText<'a, F>,
}

impl<'a, F: Fn(u8x16) -> mask8x16> Html<'a, F> {
    fn new(source: &'a str, base: Style, runs: usize, mask: F) -> Self {
        // Budget for the wrapper and short color tags. Bound the extra
        // allocation for heavily overlapping or mostly unstyled input.
        let extra = runs
            .saturating_mul(32)
            .min(source.len().saturating_mul(5))
            .min(1 << 20);
        let mut output = String::with_capacity(source.len() + extra + 128);
        output.push_str("<pre");
        write_style(&mut output, base, Style::default());
        output.push_str("><code>");
        Self {
            output,
            text: EscapedText::new(source, mask),
        }
    }

    #[inline(always)]
    fn tagged(&mut self, range: &Range<usize>, tag: &str) {
        let wrapped = !tag.is_empty();
        // Keep the common case independent of the escape loop.
        if let Some(text) = self.text.unescaped(range) {
            if wrapped {
                self.open(tag);
            }
            // Short punctuation and names dominate. A fixed-size copy avoids
            // a separate variable-length memory operation for each such run.
            match text.len() {
                1 => self.output.push_str(&text[..1]),
                2 => self.output.push_str(&text[..2]),
                3 => self.output.push_str(&text[..3]),
                4 => self.output.push_str(&text[..4]),
                _ => self.output.push_str(text),
            }
            if wrapped {
                self.output.push_str("</span>");
            }
            return;
        }
        if wrapped {
            self.open(tag);
        }
        self.write(range, wrapped);
    }

    #[inline]
    fn open(&mut self, tag: &str) {
        // A fixed-size copy lets the compiler inline the most common
        // opening tag. Always copy the actual bytes from the palette.
        const RGB_TAG_LEN: usize = r#"<span style="color:#ffffff;">"#.len();

        if tag.len() == RGB_TAG_LEN {
            self.output.push_str(&tag[..RGB_TAG_LEN]);
        } else {
            self.output.push_str(tag);
        }
    }

    #[inline]
    fn styled(
        &mut self,
        range: &Range<usize>,
        style: Style,
        base: Style,
        tags: &mut ColorCache<Style>,
    ) {
        let [r, g, b, _] = style.foreground.unwrap_or_default();
        let wrapped = style != base
            && tags.append(&mut self.output, [r, g, b], style, |out| {
                open_span(out, style, base)
            });
        self.write(range, wrapped);
    }

    #[inline]
    fn write(&mut self, range: &Range<usize>, wrapped: bool) {
        self.text.write(&mut self.output, range, escape_text);
        if wrapped {
            self.output.push_str("</span>");
        }
    }

    fn finish(mut self) -> String {
        self.output.push_str("</code></pre>");
        self.output
    }
}

fn open_span(html: &mut String, style: Style, base: Style) {
    let start = html.len();
    html.push_str("<span");
    if write_style(html, style, base) {
        html.push('>');
    } else {
        html.truncate(start);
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
