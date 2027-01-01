//! A scanner emits its own roles to exactly one statically selected projection.
//! Known ranges can be nested directly. For constructs such as substitutions,
//! reserve a parent at the opener and finish it after scanning its children.

use std::ops::Range;

use lumink_core::{
    ByteRange, Capture, CaptureId, InvalidOutput, TokenStreams, VscodeSyntaxBuilder,
};

pub(crate) type Regions = Vec<lumink_core::EmbeddedRegion<'static>>;

pub(crate) type Scopes = &'static [&'static str];

// Short inputs are dense enough to benefit from reserving the first batch.
// Cap the estimate for large comments, strings and plain text in templates.
const INITIAL_TOKENS: usize = 4096;

/// All boundaries are absolute UTF-8 byte offsets. Emit parents first,
/// siblings in source order and a matching close for each open, even at EOF.
pub(crate) trait Sink<P> {
    /// Skip work that only supplies enclosing TextMate scopes on capture paths.
    const SCOPES: bool;

    fn token(&mut self, part: P, range: Range<usize>);
    fn open(&mut self, part: P, start: usize);
    fn close(&mut self, end: usize);

    /// Pair with `close_scope` for parents that never produce a Zed capture.
    #[inline]
    fn open_scope(&mut self, part: P, start: usize) {
        if Self::SCOPES {
            self.open(part, start);
        }
    }

    #[inline]
    fn close_scope(&mut self, end: usize) {
        if Self::SCOPES {
            self.close(end);
        }
    }

    /// Offer a complete, contiguous child input to an opt-in registry.
    /// Ordinary syntax collection still emits the host fallback.
    fn embedded(&mut self, _language: &'static str, _range: Range<usize>) {}

    /// Give a child scanner a local view of a source range while writing
    /// into the host's projection. Both stacks stay open across the call.
    fn region<Q>(&mut self, offset: usize, wrap: impl Fn(Q) -> P) -> impl Sink<Q>
    where
        Self: Sized,
    {
        Region {
            sink: self,
            offset,
            wrap,
        }
    }
}

struct Region<'a, S, F> {
    sink: &'a mut S,
    offset: usize,
    wrap: F,
}

impl<Q, P, S: Sink<P>, F: Fn(Q) -> P> Sink<Q> for Region<'_, S, F> {
    const SCOPES: bool = S::SCOPES;

    #[inline]
    fn token(&mut self, part: Q, range: Range<usize>) {
        self.sink.token(
            (self.wrap)(part),
            self.offset + range.start..self.offset + range.end,
        );
    }

    #[inline]
    fn open(&mut self, part: Q, start: usize) {
        self.sink.open((self.wrap)(part), self.offset + start);
    }

    #[inline]
    fn close(&mut self, end: usize) {
        self.sink.close(self.offset + end);
    }

    fn embedded(&mut self, language: &'static str, range: Range<usize>) {
        self.sink
            .embedded(language, self.offset + range.start..self.offset + range.end);
    }
}

fn bytes(range: Range<usize>) -> ByteRange {
    (range.start as u32..range.end as u32).into()
}

fn record(regions: &mut Option<&mut Regions>, language_id: &'static str, range: Range<usize>) {
    if let Some(regions) = regions
        && !range.is_empty()
    {
        regions.push(lumink_core::EmbeddedRegion {
            language_id,
            range: bytes(range),
        });
    }
}

pub(crate) struct Zed<'a, F> {
    regions: Option<&'a mut Regions>,
    classify: F,
    captures: Vec<Capture>,
    open: Vec<Option<usize>>,
}

impl<'a, F> Zed<'a, F> {
    pub(crate) fn new(source: &str, regions: Option<&'a mut Regions>, classify: F) -> Self {
        Self {
            regions,
            classify,
            captures: Vec::with_capacity((source.len().saturating_mul(3) / 10).min(INITIAL_TOKENS)),
            open: Vec::new(),
        }
    }

    pub(crate) fn finish(self) -> TokenStreams {
        debug_assert!(self.open.is_empty());
        TokenStreams::Zed {
            captures: self.captures,
            semantic: Vec::new(),
        }
    }
}

impl<P, F: Fn(P) -> Option<CaptureId>> Sink<P> for Zed<'_, F> {
    const SCOPES: bool = false;

    fn embedded(&mut self, language: &'static str, range: Range<usize>) {
        record(&mut self.regions, language, range);
    }

    #[inline]
    fn token(&mut self, part: P, range: Range<usize>) {
        if !range.is_empty()
            && let Some(kind) = (self.classify)(part)
        {
            self.captures.push(Capture {
                range: bytes(range),
                kind,
            });
        }
    }

    fn open(&mut self, part: P, start: usize) {
        let index = (self.classify)(part).map(|kind| {
            let index = self.captures.len();
            self.captures.push(Capture {
                range: bytes(start..start),
                kind,
            });
            index
        });
        self.open.push(index);
    }

    fn close(&mut self, end: usize) {
        let Some(index) = self.open.pop().expect("no open capture") else {
            return;
        };
        let range = &mut self.captures[index].range;
        if range.start == end as u32 {
            debug_assert_eq!(self.captures.len(), index + 1);
            self.captures.pop();
        } else {
            range.end = end as u32;
        }
    }
}

pub(crate) struct Vscode<'a, F> {
    regions: Option<&'a mut Regions>,
    classify: F,
    builder: VscodeSyntaxBuilder,
}

impl<'a, F> Vscode<'a, F> {
    pub(crate) fn new(
        source: &str,
        root: Scopes,
        regions: Option<&'a mut Regions>,
        classify: F,
    ) -> Self {
        let mut builder = VscodeSyntaxBuilder::new();
        builder.reserve_layers((source.len() / 3).min(INITIAL_TOKENS));
        builder.push_layer(bytes(0..source.len()), root);
        Self {
            classify,
            builder,
            regions,
        }
    }

    pub(crate) fn finish(self, source: &str) -> Result<TokenStreams, InvalidOutput> {
        Ok(TokenStreams::Vscode {
            syntax: self.builder.finish(source)?,
            semantic: Vec::new(),
        })
    }
}

impl<P, F: Fn(P) -> Scopes> Sink<P> for Vscode<'_, F> {
    const SCOPES: bool = true;

    fn embedded(&mut self, language: &'static str, range: Range<usize>) {
        record(&mut self.regions, language, range);
    }

    #[inline]
    fn token(&mut self, part: P, range: Range<usize>) {
        self.builder.push_layer(bytes(range), (self.classify)(part));
    }

    fn open(&mut self, part: P, start: usize) {
        self.builder.open_layer(start as u32, (self.classify)(part));
    }

    fn close(&mut self, end: usize) {
        self.builder.close_layer(end as u32);
    }
}

// Keep numeric IDs aligned with the names exposed by the family.
macro_rules! captures {
    ($($variant:ident => $name:literal),+ $(,)?) => {
        #[derive(Clone, Copy)]
        #[repr(u32)]
        pub(super) enum Kind { $($variant),+ }
        pub(super) const NAMES: &[&str] = &[$($name),+];
    };
}

pub(crate) use captures;
