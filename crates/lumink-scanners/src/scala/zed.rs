//! Capture names from scalameta/metals-zed 0.2.5, languages/scala/highlights.scm.
//! The query repeats the exact function_definition rule. Emit that rule once,
//! keeping distinct matches such as a method name and its generic function role.
//! Its `_end_ident` rule also colors the name in `end Main` as a comment. Keep
//! the enclosing end-marker capture over that name.

use super::{Declaration as D, Kind, Part, Scala};

pub(super) fn zed(_: Scala, part: Part) -> Option<Kind> {
    use Part::*;
    Some(match part {
        Declaration(D::Function) => Kind::Def,
        Declaration(_) | DeclarationWord | DeclarationModifier | Control | CaseArm | Exception
        | Throw | PathKeyword(_) | EndMarker | EndFlow | ImportGiven => Kind::Keyword,
        Access | Modifier => Kind::Modifier,
        Inline => Kind::Label,
        Return => Kind::Return,
        Name(D::Class) | Type | TypeName => Kind::Type,
        Name(D::Enum) => Kind::Enum,
        Name(D::Alias) => Kind::TypeDefinition,
        Name(D::Function) | Method => Kind::Method,
        Name(D::Val | D::Var) => Kind::Variable,
        Field(_) | ClassParameter | Property => Kind::Property,
        Namespace => Kind::Namespace,
        This | InterpolatedThis => Kind::This,
        Attribute => Kind::Attribute,
        Function | Super | Interpolator => Kind::Function,
        Constructor => Kind::Constructor,
        Wildcard | Parameter | DirectiveKey => Kind::Parameter,
        SymbolicMethod | Infix | SymbolicOperator | RenameArrow | New => Kind::Operator,
        BareBracket | Bracket | BraceOpen | BraceClose => Kind::Bracket,
        Delimiter | PathDot(_) => Kind::Delimiter,
        Boolean => Kind::Boolean,
        Null => Kind::Constant,
        Number => Kind::Number,
        Character | String | DirectiveValue => Kind::String,
        Dollar => Kind::Special,
        Substitution => Kind::None,
        Shebang | LineComment | BlockComment { nested: false, .. } | EmptyComment | Directive => {
            Kind::Comment
        }
        _ => return None,
    })
}
