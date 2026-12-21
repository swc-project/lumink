//! Collect borrowable fence bodies while projecting the host syntax.

use crate::parser::{self, BlockEvent, Dialect, Event, ParseOptions, Sink, SourceLines, span_text};

use lumink_core::EmbeddedRegion;
use markdown_tree::{Block, BlockExtension, BlockKind};

pub(super) fn collect<'source>(
    source: &'source str,
    blocks: &[Block],
    regions: &mut Vec<EmbeddedRegion<'source>>,
) {
    for block in blocks {
        match &block.kind {
            BlockKind::Fence(fence) => {
                if let Some(language) = fence.lang
                    && let Some(body) = fence.code.contiguous_range()
                {
                    regions.push(EmbeddedRegion {
                        language_id: language.text(source),
                        range: (body.start as u32..body.end as u32).into(),
                    });
                }
            }
            BlockKind::BlockQuote(blocks)
            | BlockKind::Extension(
                BlockExtension::Alert { blocks, .. } | BlockExtension::Footnote { blocks, .. },
            ) => collect(source, blocks, regions),
            BlockKind::List(list) => {
                for item in &list.items {
                    collect(source, &item.blocks, regions);
                }
            }
            BlockKind::Extension(BlockExtension::DescriptionList { entries }) => {
                for entry in entries {
                    collect(source, &entry.terms, regions);
                    for description in &entry.descriptions {
                        collect(source, &description.blocks, regions);
                    }
                }
            }
            _ => {}
        }
    }
}

pub(super) struct Input<'source, 'out> {
    pub source: &'source str,
    pub regions: Option<&'out mut Vec<EmbeddedRegion<'source>>>,
}

impl Input<'_, '_> {
    pub fn parse(self, emit: impl FnMut(Event<'_>)) {
        self.run::<true>(emit);
    }

    pub fn collect_fences(self) {
        if self.regions.is_some() {
            self.run::<false>(|_| {});
        }
    }

    fn run<const SYNTAX_EVENTS: bool>(self, emit: impl FnMut(Event<'_>)) {
        let options = ParseOptions {
            dialect: Dialect::Extended,
            ..ParseOptions::default()
        };
        let mut collector = Collector::<_, SYNTAX_EVENTS> { input: self, emit };
        parser::parse_with(collector.input.source, options, &mut collector);
    }
}

struct Collector<'source, 'out, F, const SYNTAX_EVENTS: bool> {
    input: Input<'source, 'out>,
    emit: F,
}

impl<F: FnMut(Event<'_>), const SYNTAX_EVENTS: bool> Sink for Collector<'_, '_, F, SYNTAX_EVENTS> {
    const SYNTAX_EVENTS: bool = SYNTAX_EVENTS;

    fn event(&mut self, event: Event<'_>) {
        (self.emit)(event);
    }

    fn block(&mut self, _: SourceLines, block: BlockEvent) {
        if let Some(regions) = &mut self.input.regions
            && let BlockEvent::Fence(fence) = block
            && let Some(language) = fence.lang
            && let Some(range) = fence.code.contiguous_range()
        {
            regions.push(EmbeddedRegion {
                language_id: span_text(self.input.source, language),
                range,
            });
        }
    }
}
