use std::{collections::HashMap, ops::Range};

use swc_next_simd::prelude::{SimdPartialEq, mask8x16, u8x16};

use super::{ColorCache, StyledDocument, text::EscapedText};
use crate::{
    PreparedTheme, Style, StylePatch, TokenizedDocument,
    compose::{visit_styles, visit_syntax},
};

/// Render an embeddable HTML fragment. The document background covers the
/// entire code block. RGBA colors retain their alpha channel.
#[must_use]
pub fn render_html(document: &StyledDocument<'_>) -> String {
    let base = inherited_style(document.base);
    let mut html = Html::new(document.source, base, document.spans.len());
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
        if !document.semantic_tokens().is_empty() {
            return render_with_semantics(document, theme);
        }
        let tags = self.tags.get_or_insert_with(|| Box::new(Tags::new(theme)));
        if let Some(syntax) = document.vscode_syntax() {
            // Prefix IDs are local to the document. Only reuse their CSS.
            let ids = tags.bind(&syntax.styles(theme));
            let html = tags.render(document, &ids, syntax.indexed_runs().len());
            // Keep the cache bounded across documents with different scopes.
            if tags.palette.len() > COMMON_STYLES {
                self.tags = None;
            }
            html
        } else {
            let count = document.captures().unwrap_or_default().len();
            tags.render(document, &tags.captures, count)
        }
    }
}

// A semantic patch depends on the syntax below it. Cache the final tags in
// the output as we do for already composed documents.
fn render_with_semantics(document: &TokenizedDocument<'_>, theme: &PreparedTheme<'_>) -> String {
    let base = inherited_style(theme.base_style);
    let mut html = Html::new(document.source(), base, document.semantic_tokens().len());
    let mut tags = ColorCache::default();
    visit_styles(document, theme, theme.base_style, |range, style| {
        html.styled(&range, style, base, &mut tags);
    });
    html.finish()
}

const COMMON_STYLES: usize = 16;

struct Tags {
    inherited: Style,
    palette: Vec<(Style, String)>,
    captures: Vec<Option<usize>>,
}

impl Tags {
    fn new(theme: &PreparedTheme<'_>) -> Self {
        let mut tags = Self {
            inherited: inherited_style(theme.base_style),
            palette: Vec::new(),
            captures: Vec::new(),
        };
        // ID zero represents gaps, including document-level decorations.
        tags.add(theme.base_style);
        tags.captures = tags.bind(&theme.captures);
        tags
    }

    fn render(
        &self,
        document: &TokenizedDocument<'_>,
        ids: &[Option<usize>],
        count: usize,
    ) -> String {
        let mut html = Html::new(document.source(), self.inherited, count);
        visit_syntax(
            document,
            0,
            |id| ids[id],
            |range, id| html.tagged(&range, &self.palette[id].1),
        );
        html.finish()
    }

    fn add(&mut self, style: Style) -> usize {
        let mut tag = String::new();
        if style != self.inherited {
            open_span(&mut tag, style, self.inherited);
        }
        let id = self.palette.len();
        self.palette.push((style, tag));
        id
    }

    fn bind(&mut self, rules: &[Option<StylePatch>]) -> Vec<Option<usize>> {
        let base = self.palette[0].0;
        let mut other = HashMap::new();
        rules
            .iter()
            .map(|rule| {
                // Intern by resolved style so adjacent equivalent rules coalesce.
                // Bound the linear search for themes with many distinct styles.
                let style = rule.as_ref()?.apply(base, base);
                if let Some(id) = self
                    .palette
                    .iter()
                    .take(COMMON_STYLES)
                    .position(|&(s, _)| s == style)
                {
                    return Some(id);
                }
                if self.palette.len() < COMMON_STYLES {
                    return Some(self.add(style));
                }
                Some(*other.entry(style).or_insert_with(|| self.add(style)))
            })
            .collect()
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

struct Html<'a> {
    output: String,
    text: EscapedText<'a, fn(u8x16) -> mask8x16>,
}

impl<'a> Html<'a> {
    fn new(source: &'a str, base: Style, runs: usize) -> Self {
        // Budget for the wrapper and short color tags. Bound the extra
        // allocation for heavily overlapping or mostly unstyled input.
        let extra = runs.saturating_mul(32).min(2 * source.len()).min(1 << 20);
        let mut output = String::with_capacity(source.len() + extra + 128);
        output.push_str("<pre");
        write_style(&mut output, base, Style::default());
        output.push_str("><code>");
        Self {
            output,
            text: EscapedText::new(source, escapes),
        }
    }

    #[inline]
    fn tagged(&mut self, range: &Range<usize>, tag: &str) {
        let wrapped = !tag.is_empty();
        // Keep the common case independent of the escape loop.
        if let Some(text) = self.text.unescaped(range) {
            if wrapped {
                self.open(tag, text.len());
            }
            self.output.push_str(text);
            if wrapped {
                self.output.push_str("</span>");
            }
            return;
        }
        if wrapped {
            self.open(tag, range.len());
        }
        self.write(range, wrapped);
    }

    #[inline]
    fn open(&mut self, tag: &str, text_len: usize) {
        // A fixed-size copy lets the compiler inline the most common
        // opening tag. Always copy the actual bytes from the palette.
        const RGB_TAG_LEN: usize = r#"<span style="color:#ffffff;">"#.len();
        self.output.reserve(tag.len() + text_len + "</span>".len());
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
