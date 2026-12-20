//! Capture names from valentinegb/zed-groovy 1.3.0, languages/groovy/highlights.scm.

use super::{Groovy, Kind, Part, Role as R};

pub(super) fn zed(_: Groovy, part: Part) -> Option<Kind> {
    Some(match part.role {
        R::Shebang | R::LineComment | R::BlockComment => Kind::Comment,
        R::DocComment => Kind::Doc,
        R::PackageWord
        | R::ImportWord
        | R::ClassWord
        | R::Extends
        | R::Implements
        | R::Modifier
        | R::Access
        | R::Static
        | R::Final
        | R::Def
        | R::Control
        | R::Exception
        | R::Assert
        | R::New
        | R::Throws
        | R::Keyword
        | R::Cast
        | R::In
        | R::InstanceOf => Kind::Keyword,
        R::Annotation | R::AnnotationName => Kind::Attribute,
        R::Identifier | R::Binding | R::Super => Kind::Variable,
        R::This => Kind::Special,
        R::Constant | R::DefinedConstant | R::ReferenceConstant | R::Null => Kind::Constant,
        R::ClassName | R::ParentType | R::Primitive | R::Type | R::GenericName => Kind::Type,
        R::MethodName | R::CallName | R::Command => Kind::Function,
        R::Boolean => Kind::Boolean,
        R::Number => Kind::Number,
        R::String(_) => Kind::String,
        R::Dollar => Kind::Symbol,
        R::Escape => Kind::Escape,
        R::SlashOpen | R::SlashClose => Kind::Regex,
        R::Bracket
        | R::Brace
        | R::ClassEnd
        | R::ListOpen
        | R::ListClose
        | R::CallOpen
        | R::CallClose
        | R::AnnotationOpen
        | R::AnnotationClose => Kind::Bracket,
        R::Comma
        | R::CaseEnd
        | R::CallComma
        | R::ListComma
        | R::KeyColon
        | R::PathDot
        | R::Navigation
        | R::Dot
        | R::Separator => Kind::Delimiter,
        R::Assignment
        | R::Arithmetic
        | R::Comparison
        | R::Logic
        | R::Increment
        | R::Shift
        | R::SafeNavigation
        | R::Elvis
        | R::Range
        | R::SpreadMap
        | R::Match
        | R::Find
        | R::Question
        | R::Colon
        | R::Operator => Kind::Operator,
        _ => return None,
    })
}
