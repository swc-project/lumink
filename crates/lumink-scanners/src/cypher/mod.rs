//! Graph patterns are regions for Zed. TextMate uses finer roles inside
//! those regions, including labels, property keys and parameter names.

mod scan;
mod words;

use crate::projection::Scopes;
use scan::scan;

crate::languages! {
    /// Lexical highlighting for Neo4j Cypher queries.
    ///
    /// Recognizes queries, graph patterns, maps and calls without a graph
    /// schema. Procedure signatures and variable bindings are not resolved.
    struct Cypher => "cypher";
}

// Zed extension simplificare-org/cypher 0.0.1, languages/cypher/highlights.scm.
crate::captures! {
    Comment => "comment",
    String => "string",
    Escape => "string.escape",
    Number => "number",
    Boolean => "boolean",
    Constant => "constant",
    Bracket => "punctuation.bracket",
    Delimiter => "punctuation.delimiter",
    Operator => "operator",
    Keyword => "keyword",
    Return => "keyword.return",
    Type => "type",
}

#[derive(Clone, Copy)]
enum Part {
    LineComment,
    BlockComment,
    String(u8),
    Escape,
    Number,
    Boolean,
    Null,
    Pattern,
    Bracket,
    Delimiter,
    Colon,
    Dot,
    Operator,
    Logic,
    Keyword,
    Return,
    Variable,
    Label,
    Property,
    ParameterMarker,
    Parameter,
    Callable,
    Predicate,
    Namespace,
    NamespaceDot,
}

fn zed(_: Cypher, part: Part) -> Option<Kind> {
    Some(match part {
        Part::LineComment | Part::BlockComment => Kind::Comment,
        Part::String(_) => Kind::String,
        Part::Escape => Kind::Escape,
        Part::Number => Kind::Number,
        Part::Boolean => Kind::Boolean,
        Part::Pattern | Part::Null => Kind::Constant,
        Part::Bracket => Kind::Bracket,
        Part::Delimiter | Part::Colon | Part::Dot | Part::NamespaceDot => Kind::Delimiter,
        Part::Operator | Part::Logic => Kind::Operator,
        Part::Keyword | Part::Predicate => Kind::Keyword,
        Part::Return => Kind::Return,
        Part::Variable | Part::Namespace => Kind::Type,
        Part::Label | Part::Property | Part::ParameterMarker | Part::Parameter | Part::Callable => {
            return None;
        }
    })
}

// Neo4j cypher-language-support 8288c5b6, vscode-extension/syntaxes/cypher.json.
fn root(_: Cypher) -> Scopes {
    &["source.cypher"]
}

fn vscode(_: Cypher, part: Part) -> Scopes {
    match part {
        Part::LineComment => &["comment.line"],
        Part::BlockComment => &["comment.block"],
        Part::String(b'\'') => &["string.quoted.single"],
        Part::String(_) => &["string.quoted.double"],
        Part::Escape => &["constant.character.escape"],
        Part::Number | Part::Boolean => &["constant.numeric"],
        Part::Keyword | Part::Return | Part::Null | Part::Logic => &["keyword"],
        Part::Colon | Part::Dot | Part::Operator => &["keyword.operator"],
        Part::Variable | Part::Parameter => &["variable"],
        Part::Label => &["entity.name.class"],
        Part::Property => &["variable.property"],
        Part::ParameterMarker => &["entity.name.namespace"],
        Part::Callable => &["entity.name.function"],
        Part::Pattern
        | Part::Bracket
        | Part::Delimiter
        | Part::Predicate
        | Part::Namespace
        | Part::NamespaceDot => &[],
    }
}
