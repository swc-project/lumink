//! Convert family-local capture IDs into Razor's vocabulary without looking
//! up scope names while scanning. Exhaustive matches keep imports in sync.

use super::Kind;
use crate::{csharp, stylesheet};

impl From<csharp::Kind> for Kind {
    fn from(kind: csharp::Kind) -> Self {
        use csharp::Kind as CSharp;
        match kind {
            CSharp::Variable => Self::Variable,
            CSharp::Function => Self::Function,
            CSharp::Type => Self::Type,
            CSharp::Definition => Self::Definition,
            CSharp::Constructor => Self::Constructor,
            CSharp::Builtin => Self::Builtin,
            CSharp::Number => Self::Number,
            CSharp::String => Self::String,
            CSharp::Escape => Self::Escape,
            CSharp::Constant => Self::Constant,
            CSharp::Comment => Self::Comment,
            CSharp::Delimiter => Self::Delimiter,
            CSharp::Operator => Self::Operator,
            CSharp::Bracket => Self::Bracket,
            CSharp::Keyword => Self::Keyword,
            CSharp::Attribute => Self::Attribute,
            CSharp::Property => Self::Property,
            CSharp::Parameter => Self::Parameter,
        }
    }
}

impl From<stylesheet::Kind> for Kind {
    fn from(kind: stylesheet::Kind) -> Self {
        use stylesheet::Kind as Sheet;
        match kind {
            Sheet::Comment => Self::Comment,
            Sheet::Keyword => Self::Keyword,
            Sheet::KeywordOperator => Self::KeywordOperator,
            Sheet::Import => Self::Import,
            Sheet::ImportControl => Self::ImportControl,
            Sheet::Conditional => Self::CssConditional,
            Sheet::Repeat => Self::Repeat,
            Sheet::Return => Self::Return,
            Sheet::Definition => Self::CssDefinition,
            Sheet::Operator => Self::Operator,
            Sheet::Property => Self::Property,
            Sheet::Attribute => Self::Attribute,
            Sheet::Tag => Self::Tag,
            Sheet::Class => Self::Class,
            Sheet::Id => Self::Id,
            Sheet::Pseudo => Self::Pseudo,
            Sheet::Function => Self::Function,
            Sheet::BuiltinFunction => Self::BuiltinFunction,
            Sheet::Module => Self::Module,
            Sheet::Variable => Self::Variable,
            Sheet::Member => Self::Member,
            Sheet::Parameter => Self::Parameter,
            Sheet::Number => Self::Number,
            Sheet::Boolean => Self::Boolean,
            Sheet::Constant => Self::CssConstant,
            Sheet::Builtin => Self::Constant,
            Sheet::Type => Self::Type,
            Sheet::Unit => Self::Unit,
            Sheet::Label => Self::Label,
            Sheet::BuiltinType => Self::Builtin,
            Sheet::String => Self::String,
            Sheet::SpecialString => Self::Entity,
            Sheet::Embedded => Self::Embedded,
            Sheet::Bracket => Self::Bracket,
            Sheet::Delimiter => Self::Delimiter,
            Sheet::Special => Self::CssSpecial,
            Sheet::Punctuation => Self::Punctuation,
        }
    }
}
