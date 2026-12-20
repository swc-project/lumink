//! SPARQL and Turtle share the RDF term grammar. Only Turtle assigns
//! subject, predicate and object-list roles as it walks a statement.

mod lex;
mod scan;
mod vscode;

use crate::projection::Scopes;
use scan::scan;
use vscode::vscode;

crate::languages! {
    /// Query and data syntaxes for RDF. These scanners highlight RDF terms
    /// without expanding prefixes, resolving IRIs or evaluating queries.
    enum Rdf {
        /// SPARQL queries and updates.
        sparql::Sparql,
        /// Turtle triples, collections and blank node property lists.
        turtle::Turtle,
    }
}

fn root(rdf: Rdf) -> Scopes {
    match rdf {
        Rdf::Sparql => &["source.sparql"],
        Rdf::Turtle => &["source.turtle"],
    }
}

#[derive(Clone, Copy)]
enum Part {
    Comment,
    Directive,
    Declaration,
    Subject,
    Predicate,
    Objects,
    TypePredicate,
    Variable,
    BlankNode,
    Anonymous,
    Iri { typed: bool },
    Angle,
    Prefixed,
    Namespace { typed: bool },
    Prefix,
    Local,
    String { quote: u8, long: bool },
    Escape,
    TypedValue,
    Language,
    DatatypeMarker,
    Datatype,
    Boolean,
    Number,
    Keyword,
    Function,
    Existence,
    Separator,
    Operator,
    Bracket(u8),
    Delimiter(u8),
    Triple,
    TripleMark,
    Annotation,
    AnnotationMark { open: bool },
}

crate::captures! {
    Comment => "comment",
    Keyword => "keyword",
    TypePredicate => "keyword.operator",
    Function => "function",
    Parameter => "parameter",
    Variable => "variable",
    BlankNode => "variable.special",
    Uri => "string.special.uri",
    Url => "string.special.url",
    Namespace => "namespace",
    Property => "property",
    String => "string",
    Attribute => "attribute",
    Type => "type.builtin",
    Boolean => "boolean",
    Constant => "constant.builtin",
    Number => "number",
    Operator => "operator",
    Bracket => "punctuation.bracket",
    Delimiter => "punctuation.delimiter",
}

// hodgers/zed-sparql 0.0.1 and MoskitoHero/zed-turtle 0.1.0,
// languages/{sparql,turtle}/highlights.scm. Apply the string role to plain
// and language-tagged SPARQL strings too. The query requires a datatype.
fn zed(rdf: Rdf, part: Part) -> Option<Kind> {
    use Part as P;
    use Rdf::{Sparql, Turtle};
    Some(match part {
        P::Comment => Kind::Comment,
        P::Directive | P::Declaration | P::Keyword => Kind::Keyword,
        P::TypePredicate => Kind::TypePredicate,
        P::Subject | P::Variable | P::Prefixed => Kind::Variable,
        P::Predicate | P::Function | P::Existence => Kind::Function,
        P::Objects => Kind::Parameter,
        P::BlankNode | P::Anonymous => Kind::BlankNode,
        P::Iri { .. } => match rdf {
            Sparql => Kind::Uri,
            Turtle => Kind::Url,
        },
        P::Angle | P::Operator => Kind::Operator,
        P::Namespace { .. } if rdf == Sparql => return None,
        P::Namespace { .. } | P::Prefix => Kind::Namespace,
        P::Local => Kind::Property,
        P::String { .. } | P::TypedValue => Kind::String,
        P::Language | P::Separator => Kind::Attribute,
        P::DatatypeMarker if rdf == Turtle => Kind::Operator,
        P::Datatype => match rdf {
            Sparql => Kind::Attribute,
            Turtle => Kind::Type,
        },
        P::Boolean => match rdf {
            Sparql => Kind::Boolean,
            Turtle => Kind::Constant,
        },
        P::Number => Kind::Number,
        P::Bracket(b'{' | b'}') | P::TripleMark | P::AnnotationMark { .. } => Kind::Bracket,
        P::Bracket(_) if rdf == Turtle => Kind::Bracket,
        P::Delimiter(_) => Kind::Delimiter,
        P::Bracket(_) | P::DatatypeMarker | P::Escape | P::Triple | P::Annotation => return None,
    })
}
