import type { DecorationSet } from "@codemirror/view";

type Rgba = readonly [number, number, number, number];

/** A half-open UTF-8 byte range. Each RGBA channel is a byte. */
export interface StyledSpan {
  range: { start: number; end: number };
  style: {
    foreground?: Rgba | null;
    background?: Rgba | null;
    bold?: boolean | null;
    italic?: boolean | null;
    underline?: boolean | null;
    strikethrough?: boolean | null;
  };
}

/**
 * Pass the exact text Lumink analyzed, including its original line endings.
 * Spans must be disjoint and in source order. Position conversion assumes
 * CodeMirror's default line splitting.
 */
export function renderCodeMirror(source: string, spans: Iterable<StyledSpan>): DecorationSet;
