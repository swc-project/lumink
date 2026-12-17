//! Scan across style boundaries, then escape only the parts that need it.

use std::ops::Range;

use swc_next_simd::{mask8x16, u8x16};

/// The mask marks ASCII or UTF-8 lead bytes. It may overmatch because the
/// renderer applies its character rules to the entire matching window.
pub(super) struct EscapedText<'a, F> {
    source: &'a str,
    mask: F,
    window: Range<usize>,
}

impl<'a, F: Fn(u8x16) -> mask8x16> EscapedText<'a, F> {
    pub(super) fn new(source: &'a str, mask: F) -> Self {
        let window = next_window(source, 0, &mask);
        Self {
            source,
            mask,
            window,
        }
    }

    /// Borrow a whole span if it ends before the next window to escape.
    #[inline]
    pub(super) fn unescaped(&self, span: &Range<usize>) -> Option<&'a str> {
        (span.end <= self.window.start).then(|| &self.source[span.clone()])
    }

    /// Spans partition the source in order. A window may cross several of
    /// them, but the bytes must stay inside their original style.
    #[inline]
    pub(super) fn write(
        &mut self,
        out: &mut String,
        span: &Range<usize>,
        escape: impl Fn(&mut String, &str),
    ) {
        let mut start = span.start;
        while self.window.start < span.end {
            if start < self.window.start {
                out.push_str(&self.source[start..self.window.start]);
                start = self.window.start;
            }
            let end = span.end.min(self.window.end);
            escape(out, &self.source[start..end]);
            if end < self.window.end {
                return;
            }
            self.window = next_window(self.source, end, &self.mask);
            start = end;
        }
        if start < span.end {
            out.push_str(&self.source[start..span.end]);
        }
    }
}

fn next_window(source: &str, start: usize, mask: impl Fn(u8x16) -> mask8x16) -> Range<usize> {
    const WIDTH: usize = u8x16::LEN;
    let (blocks, tail) = source.as_bytes()[start..].as_chunks::<WIDTH>();
    for (i, &block) in blocks.iter().enumerate() {
        let matches = mask(u8x16::from_array(block));
        let Some(first) = matches.first_set() else {
            continue;
        };
        let offset = start + i * WIDTH;
        let first = offset + first;
        if matches.to_bitmask().is_power_of_two() {
            return first..source.ceil_char_boundary(first + 1);
        }

        // Several matches share this block. Keep adjacent blocks with
        // matches in the same scalar pass instead of rescanning per escape.
        let mut end = offset + WIDTH;
        for &next in &blocks[i + 1..] {
            if !mask(u8x16::from_array(next)).any() {
                break;
            }
            end += WIDTH;
        }
        return first..source.ceil_char_boundary(end);
    }

    // Inspect the final partial block with the scalar character rules.
    source.floor_char_boundary(source.len() - tail.len())..source.len()
}
