use super::{FSharp, Kind, Part, Role};

pub(super) fn zed(_: FSharp, part: Part) -> Option<Kind> {
    use Role::*;
    Some(match part.role {
        Keyword | KeywordWord | Control | Modifier | Computation | Arrow | CaseBar => Kind::Keyword,
        Directive => Kind::Preproc,
        Operator | Compound | Assign => Kind::Operator,
        Dot => Kind::Punctuation,
        Delimiter => Kind::Delimiter,
        Bracket | Fence => Kind::Bracket,
        Special => Kind::Special,
        Namespace => Kind::Namespace,
        Attribute => Kind::Attribute,
        Type => Kind::Type,
        Function => Kind::Function,
        Builtin => Kind::Builtin,
        Parameter => Kind::Parameter,
        Constructor => Kind::Constructor,
        Property => Kind::Property,
        Receiver => Kind::Receiver,
        Wildcard => Kind::Wildcard,
        Variable => Kind::Variable,
        Number => Kind::Number,
        String => Kind::String,
        Format => Kind::Format,
        Boolean => Kind::Boolean,
        Character => Kind::Constant,
        Unit | Null => Kind::Literal,
        LineComment(false) | BlockComment(false) => Kind::Comment,
        LineComment(true) | BlockComment(true) => Kind::Doc,
        _ => return None,
    })
}
