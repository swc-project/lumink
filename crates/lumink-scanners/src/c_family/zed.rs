//! Zed crates/grammars/src/{c,cpp}/highlights.scm (6464cbc6, 75db08ee)
//! and Akzestia/objcpp 1.0.1 (6a16814a). CUDA and OpenCL extend the
//! C++ and C vocabularies respectively.

use super::{CFamily, Directive, Group, Item, Kind as K, Name as N, Part, Role as R, Word};

pub(super) fn zed(lang: CFamily, part: Part<'_>) -> Option<K> {
    if part.replacement {
        return None;
    }
    Some(match part.role {
        R::Identifier => K::Variable,
        R::AllCaps if lang.cpp() => K::BuiltinConstant,
        R::AllCaps => K::Constant,
        R::QualifiedCall => K::FunctionCall,
        R::Constructor => K::Constructor,
        R::Name(name, _) => match name {
            N::Plain | N::Object | N::Subscript | N::Parameter | N::Macro | N::MacroParameter => {
                return None;
            }
            N::Namespace | N::Qualifier | N::Tag(Item::Namespace) | N::ParameterNamespace => {
                K::Namespace
            }
            N::Type
            | N::ParameterType
            | N::Protocol
            | N::Tag(_)
            | N::Base
            | N::TypeParameter
            | N::Alias => K::Type,
            N::Module => K::Module,
            N::Concept => K::Concept,
            N::Field | N::Member | N::Property => K::Property,
            N::Label => K::Label,
            N::Function | N::Constructor | N::Call | N::MemberCall => K::Function,
            N::BuiltinCall => K::BuiltinFunction,
            N::FunctionMacro => K::FunctionMacro,
            N::Attribute => K::Attribute,
            N::PropertyAttribute => K::Constant,
            N::Method | N::MethodComponent => K::Method,
            N::Selector => K::MethodCall,
            N::MethodParameter => K::Parameter,
        },
        R::Word(kind, word) => match (kind, word) {
            (Word::Type, "auto") => K::Type,
            (Word::Type, "BOOL" | "Class" | "id" | "IMP" | "SEL") if lang.objc() => K::BuiltinType,
            (Word::Type, _) if lang.cpp() => K::BuiltinType,
            (Word::Type, _) => K::Type,
            (Word::Boolean, _) => K::Boolean,
            (Word::Constant, _) => K::BuiltinConstant,
            (Word::Control, _) if word.starts_with('@') => K::Exception,
            (Word::Control, _) => K::Control,
            (
                Word::Builtin,
                "this" | "self" | "super" | "threadIdx" | "blockIdx" | "blockDim" | "gridDim"
                | "warpSize",
            ) => K::BuiltinVariable,
            (Word::Builtin, _) => K::BuiltinFunction,
            (
                Word::Operator,
                "and" | "and_eq" | "bitand" | "bitor" | "compl" | "not" | "not_eq" | "or" | "or_eq"
                | "xor" | "xor_eq",
            ) => K::Operator,
            (Word::Keyword, "@import") => K::Include,
            (Word::Keyword, "@synchronized") => K::Coroutine,
            (Word::Modifier, _) if word.starts_with('@') => K::TypeQualifier,
            _ => K::Keyword,
        },
        R::ObjMark => K::Special,
        R::DictionaryColon => K::Operator,
        R::FunctionSpecifier(_) => K::Keyword,
        R::Group(Group::GnuAttribute) => K::Attribute,
        R::MethodMark => K::MethodMark,
        R::MethodColon => K::Method,
        R::MessageColon | R::PropertyComma => K::Delimiter,
        R::DirectiveWord(Directive::Import | Directive::Include, _) if lang.objc() => K::Include,
        R::DirectiveWord(_, _) if lang.objc() => K::Keyword,
        R::DirectiveWord(_, _) => K::Directive,
        R::DirectiveAlias | R::Argument => K::Preproc,
        R::Defined if lang.cpp() => K::Directive,
        R::DefinedName => K::Macro,
        R::Comment(_) => K::Comment,
        R::String(_) => K::String,
        R::Escape(_) => K::Escape,
        R::Number => K::Number,
        R::Open(Group::Arguments | Group::Template { .. })
        | R::Close(Group::Arguments | Group::Template { .. }) => K::Operator,
        R::Open(_) | R::Close(_) | R::MacroParen(_) | R::RawBracket => K::Bracket,
        R::Operator(".") if !lang.cpp() || lang.objc() => K::Delimiter,
        R::Operator("<=>") => K::Spaceship,
        R::Operator("::")
        | R::ParameterScope
        | R::RawDelimiter
        | R::Comma
        | R::Semicolon
        | R::MacroComma => K::Delimiter,
        R::Colon | R::Inheritance if lang.cpp() => K::Delimiter,
        R::Operator(_) | R::Pointer | R::Arrow | R::Colon | R::Inheritance | R::LiteralSuffix => {
            K::Operator
        }
        _ => return None,
    })
}
