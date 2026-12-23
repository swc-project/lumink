# Lumink for CodeMirror

Use `renderCodeMirror` to turn a Lumink overlay into editor decorations.
Enable Lumink's `serde` feature and serialize the spans returned by
`highlight_overlay(source)?.styled().spans()`.

```js
import { EditorView } from "@codemirror/view";
import { renderCodeMirror } from "@lumink/codemirror";

const highlighting = EditorView.decorations.of(renderCodeMirror(source, spans));
```

Apply the styled document's foreground and background to the editor. After
each edit, replace the decorations with an overlay for the new source.
