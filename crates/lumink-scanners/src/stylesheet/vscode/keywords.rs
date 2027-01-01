//! Case-insensitive literal alternatives from VS Code CSS property-keywords.
//! Other stylesheet dialects have their own value and font vocabularies.

use crate::{ascii, projection::Scopes};

pub(super) fn vendored(name: &str) -> bool {
    if !matches!(
        name.as_bytes().first(),
        Some(b'-' | b'm' | b'M' | b'p' | b'P')
    ) {
        return false;
    }
    let bare = name.strip_prefix('-').unwrap_or(name);
    let Some((prefix, tail)) = bare.split_once('-') else {
        return false;
    };
    let mut scratch = [0; 6];
    let Some(prefix) = ascii::lowercase(prefix, &mut scratch) else {
        return false;
    };
    let recognized = match prefix {
        "mso" | "prince" => !name.starts_with('-'),
        "ah" | "apple" | "atsc" | "epub" | "hp" | "khtml" | "moz" | "ms" | "o" | "rim" | "ro"
        | "tc" | "wap" | "webkit" | "xv" => name.starts_with('-'),
        _ => false,
    };
    recognized && !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-')
}

#[rustfmt::skip]
pub(super) fn value(lower: &str) -> Scopes {
    match lower {
        "above" | "absolute" | "active" | "add" | "additive" | "after-edge" | "alias" | "all"
        | "all-petite-caps" | "all-scroll" | "all-small-caps" | "alpha" | "alphabetic"
        | "alternate" | "alternate-reverse" | "always" | "antialiased" | "auto" | "auto-fill"
        | "auto-fit" | "auto-pos" | "available" | "avoid" | "avoid-column" | "avoid-page"
        | "avoid-region" | "backwards" | "balance" | "baseline" | "before-edge" | "below"
        | "bevel" | "bidi-override" | "blink" | "block" | "block-axis" | "block-end"
        | "block-start" | "bold" | "bolder" | "border" | "border-box" | "both" | "bottom"
        | "bottom-outside" | "break-all" | "break-word" | "bullets" | "butt" | "capitalize"
        | "caption" | "cell" | "center" | "central" | "char" | "circle" | "clip" | "clone"
        | "close-quote" | "closest-corner" | "closest-side" | "col-resize" | "collapse" | "color"
        | "color-burn" | "color-dodge" | "column" | "column-reverse" | "common-ligatures"
        | "compact" | "condensed" | "contain" | "content" | "content-box" | "contents"
        | "context-menu" | "contextual" | "copy" | "cover" | "crisp-edges" | "crispedges"
        | "crosshair" | "cyclic" | "dark" | "darken" | "dashed" | "decimal" | "default" | "dense"
        | "diagonal-fractions" | "difference" | "digits" | "disabled" | "disc"
        | "discretionary-ligatures" | "distribute" | "distribute-all-lines" | "distribute-letter"
        | "distribute-space" | "dot" | "dotted" | "double" | "double-circle" | "downleft"
        | "downright" | "e-resize" | "each-line" | "ease" | "ease-in" | "ease-in-out" | "ease-out"
        | "economy" | "ellipse" | "ellipsis" | "embed" | "end" | "evenodd" | "ew-resize" | "exact"
        | "exclude" | "exclusion" | "expanded" | "extends" | "extra-condensed" | "extra-expanded"
        | "fallback" | "farthest-corner" | "farthest-side" | "fill" | "fill-available"
        | "fill-box" | "filled" | "fit-content" | "fixed" | "flat" | "flex" | "flex-end"
        | "flex-start" | "flip" | "flow" | "flow-root" | "forwards" | "freeze" | "from-image"
        | "full-width" | "geometricprecision" | "georgian" | "grab" | "grabbing" | "grayscale"
        | "grid" | "groove" | "hand" | "hanging" | "hard-light" | "help" | "hidden" | "hide"
        | "historical-forms" | "historical-ligatures" | "horizontal" | "horizontal-tb" | "hue"
        | "icon" | "ideograph-alpha" | "ideograph-numeric" | "ideograph-parenthesis"
        | "ideograph-space" | "ideographic" | "inactive" | "infinite" | "inherit" | "initial"
        | "inline" | "inline-axis" | "inline-block" | "inline-end" | "inline-flex" | "inline-grid"
        | "inline-list-item" | "inline-start" | "inline-table" | "inset" | "inside"
        | "inter-character" | "inter-ideograph" | "inter-word" | "intersect" | "invert"
        | "isolate" | "isolate-override" | "italic" | "jis04" | "jis78" | "jis83" | "jis90"
        | "justify" | "justify-all" | "kannada" | "keep-all" | "landscape" | "large" | "larger"
        | "left" | "light" | "lighten" | "lighter" | "line" | "line-edge" | "line-through"
        | "linear" | "linearrgb" | "lining-nums" | "list-item" | "local" | "loose" | "lowercase"
        | "lr" | "lr-tb" | "ltr" | "luminance" | "luminosity" | "main-size" | "mandatory"
        | "manipulation" | "manual" | "margin-box" | "match-parent" | "match-source"
        | "mathematical" | "max-content" | "medium" | "menu" | "message-box" | "middle"
        | "min-content" | "miter" | "mixed" | "move" | "multiply" | "n-resize" | "narrower"
        | "ne-resize" | "nearest-neighbor" | "nesw-resize" | "newspaper" | "no-change" | "no-clip"
        | "no-close-quote" | "no-common-ligatures" | "no-contextual"
        | "no-discretionary-ligatures" | "no-drop" | "no-historical-ligatures" | "no-open-quote"
        | "no-repeat" | "none" | "nonzero" | "normal" | "not-allowed" | "nowrap" | "ns-resize"
        | "numbers" | "numeric" | "nw-resize" | "nwse-resize" | "oblique" | "oldstyle-nums"
        | "open" | "open-quote" | "optimizelegibility" | "optimizequality" | "optimizespeed"
        | "optional" | "ordinal" | "outset" | "outside" | "over" | "overlay" | "overline"
        | "padding" | "padding-box" | "page" | "painted" | "pan-down" | "pan-left" | "pan-right"
        | "pan-up" | "pan-x" | "pan-y" | "paused" | "petite-caps" | "pixelated" | "plaintext"
        | "pointer" | "portrait" | "pre" | "pre-line" | "pre-wrap" | "preserve-3d" | "progress"
        | "progressive" | "proportional-nums" | "proportional-width" | "proximity" | "radial"
        | "recto" | "region" | "relative" | "remove" | "repeat" | "repeat-x" | "repeat-y"
        | "reset-size" | "reverse" | "revert" | "revert-layer" | "ridge" | "right" | "rl"
        | "rl-tb" | "round" | "row" | "row-resize" | "row-reverse" | "row-severse" | "rtl"
        | "ruby" | "ruby-base" | "ruby-base-container" | "ruby-text" | "ruby-text-container"
        | "run-in" | "running" | "s-resize" | "saturation" | "scale-down" | "screen" | "scroll"
        | "scroll-position" | "se-resize" | "semi-condensed" | "semi-expanded" | "separate"
        | "sesame" | "show" | "sideways" | "sideways-left" | "sideways-lr" | "sideways-right"
        | "sideways-rl" | "simplified" | "slashed-zero" | "slice" | "small" | "small-caps"
        | "small-caption" | "smaller" | "smooth" | "soft-light" | "solid" | "space"
        | "space-around" | "space-between" | "space-evenly" | "spell-out" | "square" | "srgb"
        | "stacked-fractions" | "start" | "static" | "status-bar" | "step-end" | "step-start"
        | "sticky" | "stretch" | "strict" | "stroke" | "stroke-box" | "style" | "sub" | "subgrid"
        | "subpixel-antialiased" | "subtract" | "super" | "sw-resize" | "swap" | "symbolic"
        | "table" | "table-caption" | "table-cell" | "table-column" | "table-column-group"
        | "table-footer-group" | "table-header-group" | "table-row" | "table-row-group"
        | "tabular-nums" | "tb" | "tb-rl" | "text" | "text-after-edge" | "text-before-edge"
        | "text-bottom" | "text-top" | "thick" | "thin" | "titling-caps" | "top" | "top-outside"
        | "touch" | "traditional" | "transparent" | "triangle" | "ultra-condensed"
        | "ultra-expanded" | "under" | "underline" | "unicase" | "unset" | "upleft" | "uppercase"
        | "upright" | "use-glyph-orientation" | "use-script" | "verso" | "vertical"
        | "vertical-ideographic" | "vertical-lr" | "vertical-rl" | "vertical-text" | "view-box"
        | "visible" | "visiblefill" | "visiblepainted" | "visiblestroke" | "w-resize" | "wait"
        | "wavy" | "weight" | "whitespace" | "wider" | "words" | "wrap" | "wrap-reverse" | "x"
        | "x-large" | "x-small" | "xx-large" | "xx-small" | "y" | "zero" | "zoom-in" | "zoom-out"
            => &["support.constant.property-value.css"],
        "arabic-indic" | "armenian" | "bengali" | "cambodian" | "cjk-decimal"
        | "cjk-earthly-branch" | "cjk-heavenly-stem" | "cjk-ideographic" | "decimal-leading-zero"
        | "devanagari" | "disclosure-closed" | "disclosure-open" | "ethiopic-halehame-am"
        | "ethiopic-halehame-ti-er" | "ethiopic-halehame-ti-et" | "ethiopic-numeric" | "gujarati"
        | "gurmukhi" | "hangul" | "hangul-consonant" | "hebrew" | "hiragana" | "hiragana-iroha"
        | "japanese-formal" | "japanese-informal" | "katakana" | "katakana-iroha" | "khmer"
        | "korean-hangul-formal" | "korean-hanja-formal" | "korean-hanja-informal" | "lao"
        | "lower-alpha" | "lower-armenian" | "lower-greek" | "lower-latin" | "lower-roman"
        | "malayalam" | "mongolian" | "myanmar" | "oriya" | "persian" | "simp-chinese-formal"
        | "simp-chinese-informal" | "tamil" | "telugu" | "thai" | "tibetan"
        | "trad-chinese-formal" | "trad-chinese-informal" | "upper-alpha" | "upper-armenian"
        | "upper-latin" | "upper-roman" | "urdu"
            => &["support.constant.property-value.list-style-type.css"],
        "arial" | "century" | "comic" | "courier" | "garamond" | "georgia" | "helvetica"
        | "impact" | "lucida" | "monospace" | "sans-serif" | "serif" | "symbol" | "system"
        | "system-ui" | "tahoma" | "times" | "trebuchet" | "ui-monospace" | "ui-rounded"
        | "ui-sans-serif" | "ui-serif" | "utopia" | "verdana" | "webdings"
            => &["support.constant.font-name.css"],
        _ => &[],
    }
}
