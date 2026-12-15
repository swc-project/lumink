//! Select fence bodies that can be passed unchanged to a guest language.

use crate::parser::{Block, BlockExtension, BlockKind};
use lumink_core::EmbeddedRegion;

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
