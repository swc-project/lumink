//! Capture names and overlapping roles follow the Zed queries in
//! zed-extensions/java (languages/java) and Damecek/zed-salesforce-extension
//! (languages/apex and the languages/soql injection).

use super::*;

pub(super) fn zed(lang: JavaFamily, part: Part) -> Option<Kind> {
    let java = lang == JavaFamily::Java;
    Some(match part {
        Part::Comment | Part::BlockComment | Part::LineComment => Kind::Comment,
        Part::Documentation if java => Kind::Documentation,
        Part::Character | Part::String | Part::TextBlock => Kind::String,
        Part::Escape if java => Kind::Escape,
        Part::Number(_) => Kind::Number,
        Part::Word(Word::True | Word::False) => Kind::Boolean,
        Part::Word(Word::Null) if java => Kind::BuiltinConstant,
        Part::Word(Word::Null) | Part::Constant | Part::EnumMember => Kind::Constant,
        Part::Word(Word::This) if java => Kind::Variable,
        Part::Word(Word::This) => Kind::BuiltinVariable,
        Part::Word(Word::Super) if java => Kind::Function,
        Part::Word(Word::Super | Word::Dml) => Kind::BuiltinFunction,
        Part::Word(_)
        | Part::ItemKeyword(_)
        | Part::InheritWord(_)
        | Part::Modifier
        | Part::MemberModifier
        | Part::Sharing
        | Part::DirectiveWord(_)
        | Part::TriggerOn
        | Part::TriggerEvent => Kind::Keyword,
        Part::ClassLiteral => Kind::Keyword,
        Part::AnnotationName | Part::ItemName(Item::AnnotationType) if java => Kind::Attribute,
        Part::AnnotationName => Kind::Keyword,
        Part::At | Part::KnownAt => Kind::Special,
        Part::Identifier => Kind::Variable,
        Part::AnnotationKey if !java => Kind::Property,
        Part::Label => Kind::Label,
        Part::ItemName(Item::Enum) if java => Kind::Enum,
        Part::ItemName(Item::Module) => return None,
        Part::Primitive if !java => Kind::BuiltinType,
        Part::ItemName(_)
        | Part::Primitive
        | Part::Type
        | Part::PrimitiveArray
        | Part::ObjectArray
        | Part::Inferred
        | Part::Builtin
        | Part::Generic
        | Part::Base(_)
        | Part::TypeReference => Kind::Type,
        Part::Method | Part::SystemMethod => Kind::Function,
        Part::Constructor => Kind::Constructor,
        Part::Object if java => Kind::Constructor,
        Part::Object => Kind::Type,
        Part::Parameter | Part::Component if java => Kind::Variable,
        Part::MethodParameter | Part::Parameter => Kind::Parameter,
        Part::Variable | Part::Local | Part::System if !java => Kind::Variable,
        Part::Field | Part::Property | Part::Member | Part::TriggerProperty => Kind::Property,
        Part::Open(_)
        | Part::Close(_)
        | Part::Left(_)
        | Part::Right(_)
        | Part::Square(_)
        | Part::Angle(_) => Kind::Bracket,
        Part::Dot | Part::PathDot | Part::Semi | Part::Comma | Part::Varargs => Kind::Delimiter,
        Part::Op(Op::Colon | Op::Iterator) if !java => Kind::Delimiter,
        Part::Op(Op::Question) if !java => return None,
        Part::Op(_) | Part::ComparisonMark | Part::Wildcard => Kind::Operator,
        Part::Query(Query::Field) => Kind::Property,
        Part::Query(Query::Object) => Kind::Type,
        Part::Query(Query::Function) => Kind::Function,
        Part::Query(Query::Operator) => Kind::Operator,
        Part::Query(Query::Binding) => Kind::Variable,
        Part::Query(Query::Punctuation) => Kind::Punctuation,
        Part::Query(_) => Kind::Keyword,
        _ => return None,
    })
}
