//! A shared scanner for two related formats. Only projections know editor names.

mod scan;
mod span;
mod vscode;
mod zed;

use crate::projection::{Scopes, Sink};
use span::Span;
use vscode::{root, vscode};
use zed::zed;

crate::languages! {
    /// INI and dotenv use the same assignment structure with different value rules.
    /// Each variant has a separate language ID for embedded highlighters.
    enum Config {
        /// INI sections, assignments, quoted values and `;` or `#` comments.
        ini::Ini,
        /// dotenv assignments, optional `export`, `#` comments and variable references.
        dotenv::Dotenv,
    }
}

#[derive(Clone, Copy)]
enum Quote {
    Single,
    Double,
}

#[derive(Clone, Copy)]
enum Part {
    Section,
    SectionName,
    Bracket,
    Export,
    Key,
    Equals,
    Number,
    Boolean,
    Bare,
    InterpolatedValue,
    Fragment,
    String(Quote),
    OpenQuote,
    CloseQuote,
    Escape,
    Expansion,
    Dollar,
    OpenVariable,
    Variable,
    CloseVariable,
    Comment(u8),
    CommentMarker,
}

crate::captures! {
    Comment => "comment",
    Keyword => "keyword",
    Property => "property",
    Operator => "operator",
    Number => "number",
    Boolean => "boolean",
    String => "string",
    Escape => "string.escape",
    Variable => "variable",
    Bracket => "punctuation.bracket",
    Type => "type",
    Constant => "constant",
    Embedded => "embedded",
    Special => "punctuation.special",
}

fn scan<S: Sink<Part>>(config: Config, source: &str, sink: &mut S) {
    scan::document(config, Span::new(source), |part, range| {
        // Zed captures a braced expansion both on its own and in the
        // query that selects its delimiters.
        if !S::SCOPES && matches!(part, Part::Expansion) {
            sink.token(part, range.clone());
        }
        sink.token(part, range)
    });
}
