import { Decoration } from "@codemirror/view";

// Walk sorted UTF-8 byte endpoints once. CodeMirror counts UTF-16 code units
// and represents each physical line break by one document position.
function documentPositions(source) {
  let byte = 0;
  let index = 0;
  let position = 0;
  return target => {
    if (!Number.isSafeInteger(target) || target < byte) {
      throw new RangeError("expected ordered byte offsets");
    }
    while (byte < target && index < source.length) {
      const cp = source.codePointAt(index);
      const width = cp > 0xffff ? 2 : 1;
      const endsCRLF = cp === 10 && index > 0 && source.charCodeAt(index - 1) === 13;
      byte += cp < 0x80 ? 1 : cp < 0x800 ? 2 : cp < 0x10000 ? 3 : 4;
      position += endsCRLF ? 0 : width;
      index += width;
    }
    if (byte !== target) throw new RangeError("span endpoint is outside the source or splits a character");
    return position;
  };
}

function hex(channels) {
  if (channels.length !== 4 || !channels.every(n => Number.isInteger(n) && n >= 0 && n <= 255)) {
    throw new TypeError("expected four RGBA channels");
  }
  const size = channels[3] === 255 ? 3 : 4;
  let color = "#";
  for (let i = 0; i < size; i++) color += channels[i].toString(16).padStart(2, "0");
  return color;
}

function css(style) {
  const rules = [];
  if (style.foreground != null) rules.push("color:" + hex(style.foreground));
  if (style.background != null) rules.push("background-color:" + hex(style.background));
  if (style.bold != null) rules.push("font-weight:" + (style.bold ? "bold" : "normal"));
  if (style.italic != null) rules.push("font-style:" + (style.italic ? "italic" : "normal"));
  if (style.underline != null || style.strikethrough != null) {
    const lines = [];
    if (style.underline) lines.push("underline");
    if (style.strikethrough) lines.push("line-through");
    rules.push("text-decoration-line:" + (lines.join(" ") || "none"));
  }
  return rules.join(";");
}

export function renderCodeMirror(source, spans) {
  const position = documentPositions(source);
  const marks = new Map();
  const ranges = [];
  for (const {range, style} of spans) {
    const from = position(range.start);
    const to = position(range.end);
    if (from === to) continue;
    const properties = css(style);
    if (!properties) continue;
    let mark = marks.get(properties);
    if (!mark) {
      mark = Decoration.mark({attributes: {style: properties}});
      marks.set(properties, mark);
    }
    ranges.push(mark.range(from, to));
  }
  return Decoration.set(ranges);
}
