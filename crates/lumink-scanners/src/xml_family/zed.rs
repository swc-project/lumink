//! sweetppro/zed-xml 0.2.0, languages/xml/highlights.scm (9861eea1).
//! XML keeps an entire qualified name together. Quoted attribute values
//! include their delimiters and any child references.

use super::{Literal, Name, Part, XmlFamily};
use crate::markup::Kind;

pub(super) fn zed(lang: XmlFamily, part: Part<'_>) -> Option<Kind> {
    use Literal::*;
    use Part as P;
    if lang == XmlFamily::Xhtml {
        if let Some(token) = part.xhtml() {
            return token.zed();
        }
        if matches!(part, P::Predefined | P::Text) {
            return None;
        }
    }
    Some(match part {
        P::Embedded(fragment) => return fragment.zed(),
        P::TagBegin | P::TagEnd | P::DeclarationMark | P::InstructionMark | P::Delimiter => {
            Kind::Delimiter
        }
        P::Name(Name::Attribute) | P::PseudoName | P::Property => Kind::Property,
        P::Name(_) | P::Element => Kind::Tag,
        P::Equals | P::PseudoEquals | P::Operator => Kind::Operator,
        P::Quoted(Attribute | Pseudo | Entity | Default, _) | P::String => Kind::String,
        P::Quoted(Public | DocumentPublic, _) | P::Value(Encoding) | P::SpecialString => {
            Kind::SpecialString
        }
        P::Quote(Instruction, _) => return None,
        P::Quote(_, _) => Kind::Delimiter,
        P::Value(Version) => Kind::Number,
        P::Value(Standalone) => Kind::Boolean,
        P::Value(System | NotationUri | DocumentUri) => Kind::Link,
        P::Reference(..) | P::ParameterReference | P::Constant | P::EntityName => Kind::Constant,
        P::Predefined => Kind::BuiltinConstant,
        P::Comment => Kind::Comment,
        P::CdataMark => Kind::Heading,
        P::Text => Kind::Markup,
        P::Raw => Kind::Raw,
        P::Instruction(true) => Kind::Embedded,
        P::Target | P::DoctypeKeyword | P::DocumentIdKeyword | P::EntityKeyword | P::Keyword => {
            Kind::Keyword
        }
        P::Root => Kind::Type,
        P::Type => Kind::BuiltinType,
        P::SubsetMark | P::Bracket => Kind::Bracket,
        P::Symbol => Kind::StringSymbol,
        P::Label => Kind::Label,
        P::Modifier => Kind::Attribute,
        P::BadReference | P::BadComment | P::Error => Kind::Error,
        _ => return None,
    })
}
