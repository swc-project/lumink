//! VS Code's html.tmLanguage.json (TextMate html.tmbundle 0c3d5ee5).
//! Scopes containing a matched name use a static vocabulary. Unbounded
//! user names retain their common scope prefix.

use super::{Scopes, Token};
use crate::ascii;

impl Token<'_> {
    pub(crate) fn vscode(self) -> Scopes {
        match self {
            Self::Tag(name, closing) => tag(name, closing),
            Self::TagBegin => &["punctuation.definition.tag.begin.html"],
            Self::TagName | Self::DoctypeName => &["entity.name.tag.html"],
            Self::TagEnd => &["punctuation.definition.tag.end.html"],
            Self::Attribute(name) => attribute(name),
            Self::AttributeName | Self::DoctypeValue => &["entity.other.attribute-name.html"],
            Self::Equals => &["punctuation.separator.key-value.html"],
            Self::Quoted(b'"') | Self::DoctypeString => &["string.quoted.double.html"],
            Self::Quoted(b'\'') => &["string.quoted.single.html"],
            Self::Quoted(_) => &["string.unquoted.html"],
            Self::QuoteBegin => &["punctuation.definition.string.begin.html"],
            Self::QuoteEnd => &["punctuation.definition.string.end.html"],
            Self::Value => &[],
            Self::Entity(name, _) => entity(name),
            Self::EntityMark => &["punctuation.definition.entity.html"],
            Self::Comment => &["comment.block.html"],
            Self::CommentMark => &["punctuation.definition.comment.html"],
            Self::Doctype => &["meta.tag.metadata.doctype.html"],
            Self::Cdata => &["meta.tag.metadata.cdata.html"],
            Self::CdataBody => &["string.other.inline-data.html"],
            Self::Embedded => &["meta.embedded.block.html"],
            Self::EmbeddedLeading => &["punctuation.whitespace.embedded.leading.html"],
            Self::EmbeddedTrailing => &["punctuation.whitespace.embedded.trailing.html"],
            Self::ScriptEnd => &["source.js-ignored-vscode"],
            Self::StyleEnd => &["source.css-ignored-vscode"],
            Self::InlineStyle => &["meta.embedded.line.css"],
            Self::InlineScript => &["meta.embedded.line.js"],
            Self::StyleValue => &["source.css"],
            Self::ScriptValue => &["source.js"],
        }
    }
}

fn tag(name: &str, closing: bool) -> Scopes {
    let mut lower = [0; 12];
    let name = ascii::lowercase(name, &mut lower).unwrap_or(name);
    macro_rules! tags {
        ($($group:literal [$($regular:literal),*] [$($void:literal),*]),+ $(,)?) => {
            match name {
                $($($regular => if closing {
                    &[concat!("meta.tag.", $group, ".", $regular, ".end.html")]
                } else {
                    &[concat!("meta.tag.", $group, ".", $regular, ".start.html")]
                },)*
                $($void => &[concat!("meta.tag.", $group, ".", $void, ".void.html")],)*)+
                _ if name.contains('-') && closing => &["meta.tag.custom.end.html"],
                _ if name.contains('-') => &["meta.tag.custom.start.html"],
                _ => &["meta.tag.other"],
            }
        };
    }
    tags!(
        "metadata" ["noscript", "script", "style", "title"] ["base", "link", "meta", "basefont", "isindex"],
        "structure" [
            "address", "article", "aside", "blockquote", "body", "button", "caption",
            "colgroup", "datalist", "dd", "details", "dialog", "div", "dl", "dt",
            "fieldset", "figcaption", "figure", "footer", "form", "head", "header",
            "hgroup", "html", "h1", "h2", "h3", "h4", "h5", "h6", "label", "legend",
            "li", "main", "map", "math", "menu", "meter", "nav", "ol", "optgroup",
            "option", "output", "p", "pre", "progress", "section", "select", "slot",
            "summary", "svg", "table", "tbody", "td", "template", "textarea", "tfoot",
            "th", "thead", "tr", "ul", "center", "frameset", "noembed", "noframes"
        ] ["col", "hr", "input"],
        "inline" [
            "a", "abbr", "b", "bdi", "bdo", "cite", "code", "data", "del", "dfn",
            "em", "i", "ins", "kbd", "mark", "q", "rp", "rt", "ruby", "s", "samp",
            "small", "span", "strong", "sub", "sup", "time", "u", "var", "acronym",
            "big", "blink", "font", "strike", "tt", "xmp"
        ] ["area", "br", "wbr"],
        "object" ["audio", "canvas", "iframe", "object", "picture", "video", "applet"]
                 ["embed", "img", "param", "source", "track", "frame"],
        "other" ["dir", "keygen", "listing", "menuitem", "plaintext", "spacer"] []
    )
}

macro_rules! scopes {
    ($name:expr, $default:expr, $($prefix:literal [$($word:literal),+ $(,)?]),+ $(,)?) => {
        match $name {
            $($($word => &[concat!($prefix, $word, ".html")],)+)+
            _ => $default,
        }
    };
}

fn attribute(name: &str) -> Scopes {
    let mut lower = [0; 32];
    let name = ascii::lowercase(name, &mut lower).unwrap_or(name);
    if let Some(event) = name.strip_prefix("on") {
        return scopes!(event, &["meta.attribute.event-handler"],
            "meta.attribute.event-handler." [
                "abort", "afterprint", "auxclick", "beforeprint", "beforeunload", "blur",
                "cancel", "canplay", "canplaythrough", "change", "click", "close", "contextmenu",
                "copy", "cuechange", "cut", "dblclick", "drag", "dragend", "dragenter", "dragexit",
                "dragleave", "dragover", "dragstart", "drop", "durationchange", "emptied", "ended",
                "error", "focus", "hashchange", "input", "invalid", "keydown", "keypress", "keyup",
                "languagechange", "load", "loadeddata", "loadedmetadata", "loadend", "loadstart",
                "message", "messageerror", "mousedown", "mouseenter", "mouseleave", "mousemove",
                "mouseout", "mouseover", "mouseup", "offline", "online", "pagehide", "pageshow",
                "paste", "pause", "play", "playing", "popstate", "progress", "ratechange",
                "rejectionhandled", "reset", "resize", "scroll", "securitypolicyviolation", "seeked",
                "seeking", "select", "stalled", "storage", "submit", "suspend", "timeupdate",
                "toggle", "unhandledrejection", "unload", "volumechange", "waiting", "wheel"
            ]
        );
    }
    if name.starts_with("data-") {
        return scopes!(name, &["meta.attribute.data-x"],
            "meta.attribute.data-x." [
                "data-id", "data-name", "data-key", "data-type", "data-value", "data-x",
                "data-y", "data-test", "data-testid", "data-foo", "data-bar", "data-count",
                "data-url", "data-index", "data-action", "data-state", "data-target", "data-toggle"
            ]
        );
    }
    scopes!(name, &["meta.attribute.unrecognized"],
        "meta.attribute." [
            "abbr", "accept", "accept-charset", "accesskey", "action", "align", "as",
            "allowfullscreen", "allowpaymentrequest", "allowusermedia", "alt", "async",
            "autocapitalize", "autocomplete", "autofocus", "autoplay", "bgcolor", "border",
            "charset", "checked", "cite", "class", "color", "cols", "colspan", "content",
            "contenteditable", "controls", "coords", "crossorigin", "data", "datetime",
            "decoding", "default", "defer", "dir", "dirname", "disabled", "download",
            "draggable", "enctype", "for", "form", "formaction", "formenctype", "formmethod",
            "formnovalidate", "formtarget", "headers", "height", "hidden", "high", "href",
            "hreflang", "http-equiv", "id", "inputmode", "integrity", "is", "ismap", "itemid",
            "itemprop", "itemref", "itemscope", "itemtype", "kind", "label", "lang", "list",
            "loop", "low", "manifest", "max", "maxlength", "media", "method", "min", "minlength",
            "multiple", "muted", "name", "nomodule", "nonce", "novalidate", "open", "optimum",
            "pattern", "ping", "placeholder", "playsinline", "poster", "preload", "readonly",
            "referrerpolicy", "rel", "required", "reversed", "rows", "rowspan", "sandbox", "scope",
            "selected", "shape", "size", "sizes", "slot", "span", "spellcheck", "src", "srcdoc",
            "srclang", "srcset", "start", "step", "style", "tabindex", "target", "title",
            "translate", "type", "typemustmatch", "usemap", "value", "width", "wrap"
        ],
        "meta.attribute.unrecognized." [
            "aria-label", "aria-labelledby", "aria-describedby", "aria-hidden", "aria-live",
            "aria-current", "aria-expanded", "aria-controls", "aria-pressed", "aria-selected",
            "role", "loading", "inert", "popover", "fetchpriority", "allow", "part", "version", "encoding", "standalone",
            "xmlns", "xml:base", "xml:id", "xml:lang", "xml:space"
        ]
    )
}

fn entity(name: &str) -> Scopes {
    if name.starts_with("#x") || name.starts_with("#X") {
        return &["constant.character.entity.numeric.hexadecimal.html"];
    }
    if name.starts_with('#') {
        return &["constant.character.entity.numeric.decimal.html"];
    }
    scopes!(name, &["constant.character.entity.named"],
        "constant.character.entity.named." [
            "amp", "lt", "gt", "quot", "apos", "nbsp", "copy", "reg", "trade", "cent",
            "pound", "yen", "euro", "sect", "para", "hearts", "clubs", "diams", "spades",
            "middot", "bull", "times", "divide", "minus", "plusmn", "infin", "deg", "micro",
            "alpha", "beta", "gamma", "Delta", "pi", "sigma", "le", "ge", "ne", "asymp",
            "larr", "rarr", "uarr", "darr", "harr", "rArr", "laquo", "raquo", "lsquo",
            "rsquo", "ldquo", "rdquo", "hellip", "ndash", "mdash", "thinsp", "ensp",
            "emsp", "zwj", "zwnj", "eacute", "auml", "ouml", "uuml", "AMP", "LT",
            "GT", "QUOT", "COPY", "REG"
        ]
    )
}
