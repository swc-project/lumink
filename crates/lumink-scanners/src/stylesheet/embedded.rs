//! The host bounds each CSS fragment. Let it consume an interpolation
//! inside the active CSS call stack instead of restarting at a statement.

use std::ops::Range;

use super::{CssFragment, Part, Sink, Stylesheet, scan};

pub(crate) trait Host<'s> {
    type Token;
    type Output: Sink<Self::Token>;

    fn output(&mut self) -> &mut Self::Output;
    fn wrap(fragment: CssFragment<'s>) -> Self::Token;
}

pub(crate) fn embedded<'s, H: Host<'s>>(
    source: &'s str,
    start: usize,
    host: &mut H,
    boundary: impl Fn(usize) -> usize,
    mut inject: impl FnMut(&mut H, usize) -> Option<usize>,
) -> usize {
    let mut finished = false;
    scan::document(
        Stylesheet::Css,
        &source[..boundary(start)],
        start,
        &mut Embedded(host),
        |sink, at| {
            if finished || at == source.len() {
                return None;
            }
            let Some(next) = inject(sink.0, at) else {
                finished = true;
                return None;
            };
            debug_assert!(next > at);
            Some((next, &source[..boundary(next)]))
        },
    )
}

struct Embedded<'h, H>(&'h mut H);

impl<'s, H: Host<'s>> Sink<Part<'s>> for Embedded<'_, H> {
    const SCOPES: bool = H::Output::SCOPES;

    fn token(&mut self, part: Part<'s>, range: Range<usize>) {
        self.0
            .output()
            .token(H::wrap(CssFragment(Stylesheet::Css, part)), range);
    }

    fn open(&mut self, part: Part<'s>, start: usize) {
        self.0
            .output()
            .open(H::wrap(CssFragment(Stylesheet::Css, part)), start);
    }

    fn close(&mut self, end: usize) {
        self.0.output().close(end);
    }
}
