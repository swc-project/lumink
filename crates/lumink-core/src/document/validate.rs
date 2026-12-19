//! Adapter diagnostics. Only compiled with debug assertions.

use super::{InvalidOutput, Request, TokenizedDocument};
use crate::{ByteRange, EmbeddedRegion, LanguageMetadata, Mode};

pub(super) fn source(source: &str) -> Result<(), InvalidOutput> {
    u32::try_from(source.len()).map_err(|_| InvalidOutput::SourceTooLarge)?;
    Ok(())
}

pub(super) fn metadata(metadata: &LanguageMetadata) -> Result<(), InvalidOutput> {
    if metadata.legend.token_modifiers.len() > u32::BITS as usize {
        return Err(InvalidOutput::TooManyModifiers);
    }
    Ok(())
}

pub(super) fn streams(
    request: Request,
    document: &TokenizedDocument<'_>,
) -> Result<(), InvalidOutput> {
    let mode = document.mode;
    let returned = match document.syntax_mode() {
        None => Mode::SemanticOnly,
        Some(_) if mode == Mode::SyntaxOnly && document.semantic_tokens().is_empty() => {
            Mode::SyntaxOnly
        }
        Some(_) => Mode::Combined,
    };
    if returned != mode {
        return Err(InvalidOutput::WrongOutputMode {
            requested: mode,
            returned,
        });
    }
    if let (Request::Highlight(_, requested), Some(returned)) = (request, document.syntax_mode())
        && returned != requested
    {
        return Err(InvalidOutput::WrongSyntax {
            requested,
            returned,
        });
    }

    let valid = |range: ByteRange| {
        !range.is_empty()
            && document.source.is_char_boundary(range.start as usize)
            && document.source.is_char_boundary(range.end as usize)
    };
    if let Some(captures) = document.captures() {
        let mut previous = None;
        for (index, capture) in captures.iter().enumerate() {
            if !valid(capture.range) {
                return Err(InvalidOutput::CaptureRange(index));
            }
            let key = (capture.range.start, std::cmp::Reverse(capture.range.end));
            if previous.is_some_and(|last| last > key) {
                return Err(InvalidOutput::CaptureOrder(index));
            }
            previous = Some(key);
            if capture.kind.0 as usize >= document.metadata.capture_names.len() {
                return Err(InvalidOutput::CaptureId(index));
            }
        }
    }
    // The adapter may have built these runs against a different source.
    if let Some(syntax) = document.vscode_syntax()
        && let Some(index) = syntax
            .indexed_runs()
            .iter()
            .position(|&(range, _)| !valid(range))
    {
        return Err(InvalidOutput::VscodeRun(index));
    }

    let legend = &document.metadata.legend;
    let mask = u32::MAX
        .checked_shl(legend.token_modifiers.len() as u32)
        .unwrap_or(0);
    for (index, token) in document.semantic_tokens().iter().enumerate() {
        if !valid(token.range) {
            return Err(InvalidOutput::SemanticRange(index));
        }
        if token.kind.0 as usize >= legend.token_types.len() {
            return Err(InvalidOutput::SemanticType(index));
        }
        if token.modifiers & mask != 0 {
            return Err(InvalidOutput::SemanticModifiers(index));
        }
    }
    Ok(())
}

pub(super) fn regions(source: &str, regions: &[EmbeddedRegion<'_>]) -> Result<(), InvalidOutput> {
    for (index, region) in regions.iter().enumerate() {
        let range = region.range;
        if range.start > range.end
            || !source.is_char_boundary(range.start as usize)
            || !source.is_char_boundary(range.end as usize)
            || (!range.is_empty() && range.end - range.start == source.len() as u32)
        {
            return Err(InvalidOutput::EmbeddedRange(index));
        }
    }
    Ok(())
}

pub(super) fn disjoint(regions: &[EmbeddedRegion<'_>]) -> Result<(), InvalidOutput> {
    let mut previous_end = 0;
    for (index, region) in regions
        .iter()
        .enumerate()
        .filter(|(_, region)| !region.range.is_empty())
    {
        if region.range.start < previous_end {
            return Err(InvalidOutput::EmbeddedOverlap(index));
        }
        previous_end = region.range.end;
    }
    Ok(())
}
