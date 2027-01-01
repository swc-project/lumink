use super::{Part, Rdf, Scopes};

// faubulous/mentor-vscode 0.7.2, src/languages/{sparql,turtle}.
// Prefixed names carry two layers only on the namespace, not the local name.
pub(super) fn vscode(rdf: Rdf, part: Part) -> Scopes {
    macro_rules! scope {
        ($name:literal) => {
            match rdf {
                Rdf::Sparql => &[concat!($name, ".sparql")],
                Rdf::Turtle => &[concat!($name, ".turtle")],
            }
        };
    }
    use Part as P;
    match part {
        P::Comment => scope!("comment.line.number-sign"),
        P::Directive => scope!("keyword.control.directive"),
        P::Variable => &["variable.parameter.sparql"],
        P::BlankNode => scope!("variable.other.blank-node.labeled"),
        P::Anonymous => scope!("variable.other.blank-node.anonymous"),
        P::Iri { typed: false } | P::TripleMark => scope!("variable.other.constant"),
        P::Namespace { typed: false } => match rdf {
            Rdf::Sparql => &["storage.modifier", "storage.modifier.prefix.sparql"],
            Rdf::Turtle => &["storage.modifier", "storage.modifier.prefix.turtle"],
        },
        P::String { quote, long } => match (quote, long) {
            (b'"', false) => scope!("string.quoted.double"),
            (b'"', true) => scope!("string.quoted.triple.double"),
            (_, false) => scope!("string.quoted.single"),
            (_, true) => scope!("string.quoted.triple.single"),
        },
        P::Escape => scope!("constant.character.escape"),
        P::Language => scope!("entity.name.function"),
        P::Datatype if rdf == Rdf::Sparql => &["entity.name.function.sparql"],
        P::Datatype | P::DatatypeMarker => match rdf {
            Rdf::Sparql => &["entity.name.function.sparql", "entity.name.function.sparql"],
            Rdf::Turtle => &["entity.name.function.turtle", "entity.name.function.turtle"],
        },
        P::Number => scope!("constant.numeric"),
        P::Boolean => match rdf {
            Rdf::Sparql => &["constant.numeric.sparql"],
            Rdf::Turtle => &["constant.language.boolean.turtle"],
        },
        P::Keyword | P::TypePredicate | P::Existence | P::Separator => scope!("keyword.control"),
        P::Function => &["support.function.sparql"],
        P::Operator => scope!("keyword.operator.logical"),
        P::Delimiter(b';') => scope!("punctuation.separator.predicate-object-list"),
        P::Delimiter(b',') => scope!("punctuation.separator.object-list"),
        // The SPARQL operator regex also matches '.', hiding this more
        // specific scope for the end of a triple.
        P::Delimiter(_) => scope!("punctuation.terminator.statement"),
        P::Triple => scope!("meta.triple-term"),
        P::Annotation => scope!("meta.annotation"),
        P::AnnotationMark { open: true } => scope!("punctuation.definition.annotation.begin"),
        P::AnnotationMark { open: false } => scope!("punctuation.definition.annotation.end"),
        _ => &[],
    }
}
