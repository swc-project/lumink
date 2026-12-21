//! Collect borrowable fence bodies while projecting the host syntax.

use crate::parser::{
    self, BlockEvent, Dialect, Event, EventKind, ParseOptions, Sink, SourceLines, SyntaxKind,
    span_text,
};
use lumink_core::EmbeddedRegion;

pub(super) struct Input<'source, 'out> {
    pub source: &'source str,
    pub regions: Option<&'out mut Vec<EmbeddedRegion<'source>>>,
}

fn options() -> ParseOptions {
    ParseOptions {
        dialect: Dialect::Extended,
        ..ParseOptions::default()
    }
}

impl Input<'_, '_> {
    pub fn zed(self, emit: impl FnMut(Event<'_>)) {
        self.project::<false>(emit);
    }

    pub fn vscode(self, emit: impl FnMut(Event<'_>)) {
        self.project::<true>(emit);
    }

    fn project<const VSCODE: bool>(self, emit: impl FnMut(Event<'_>)) {
        let source = self.source;
        let mut sink = SyntaxSink::<_, VSCODE> { input: self, emit };
        parser::parse_with(source, options(), &mut sink);
    }

    pub fn collect_fences(mut self) {
        if self.regions.is_some() {
            parser::parse_with(self.source, options(), &mut self);
        }
    }
}

impl Sink for Input<'_, '_> {
    const SYNTAX_EVENTS: bool = false;

    fn block(&mut self, _: SourceLines, block: BlockEvent) {
        if let Some(regions) = &mut self.regions
            && let BlockEvent::Fence(fence) = block
            && let Some(language) = fence.lang
            && let Some(range) = fence.code.contiguous_range()
        {
            regions.push(EmbeddedRegion {
                language_id: span_text(self.source, language),
                range,
            });
        }
    }
}

struct SyntaxSink<'source, 'out, F, const VSCODE: bool> {
    input: Input<'source, 'out>,
    emit: F,
}

impl<F: FnMut(Event<'_>), const VSCODE: bool> Sink for SyntaxSink<'_, '_, F, VSCODE> {
    // Keep this filter at the emission site even when the projection is too large to inline.
    #[inline(always)]
    fn event(&mut self, event: Event<'_>) {
        match event.kind {
            EventKind::Token(SyntaxKind::SoftBreak | SyntaxKind::HardBreak) => return,
            // VS Code needs literal punctuation and list scopes on blank lines.
            EventKind::Token(SyntaxKind::Text | SyntaxKind::Blank) if !VSCODE => return,
            _ => {}
        }
        (self.emit)(event);
    }

    fn block(&mut self, lines: SourceLines, block: BlockEvent) {
        self.input.block(lines, block);
    }
}
