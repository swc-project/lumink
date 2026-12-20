//! After a declaration keyword, classify just the next name. Escaped names
//! and member accesses bypass this table, even if they spell a keyword.

use super::Role;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Expect {
    Expression,
    Statement,
    Routine,
    Parameters,
    Parameter,
    Delegate,
    DelegateName,
    TypeDeclaration,
    Type,
    QualifiedType,
    Attribute,
    OptionName,
    OptionValue,
    Property,
    Member,
    Label,
    Variable,
    Call,
}

pub(super) fn keyword(word: &str) -> Option<(Role, Expect)> {
    use Expect::*;
    let role = match word {
        "class" | "structure" | "module" | "interface" | "enum" => {
            return Some((Role::Storage, TypeDeclaration));
        }
        "option" => return Some((Role::Storage, OptionName)),
        "delegate" => return Some((Role::Storage, Delegate)),
        "property" | "event" => return Some((Role::Storage, Property)),
        "sub" | "function" => return Some((Role::RoutineKey, Routine)),
        "byval" | "byref" | "optional" | "paramarray" => return Some((Role::Modifier, Parameter)),
        "as" => return Some((Role::WordOperator, Type)),
        "inherits" | "implements" | "new" | "imports" | "namespace" | "of" => {
            return Some((Role::Storage, Type));
        }
        "call" => return Some((Role::Storage, Call)),
        "goto" => return Some((Role::Control, Label)),
        "true" | "false" => Role::Boolean,
        "nothing" => Role::Nothing,
        "me" | "mybase" | "myclass" | "global" => Role::Receiver,
        "boolean" | "byte" | "char" | "date" | "decimal" | "double" | "integer" | "long"
        | "object" | "sbyte" | "short" | "single" | "string" | "uinteger" | "ulong" | "ushort" => {
            Role::Primitive
        }
        "addressof" | "and" | "andalso" | "is" | "isnot" | "like" | "mod" | "not" | "or"
        | "orelse" | "typeof" | "xor" => Role::WordOperator,
        "public" | "private" | "shared" | "protected" | "friend" | "default" | "mustinherit"
        | "mustoverride" | "narrowing" | "notinheritable" | "notoverridable" | "overloads"
        | "overridable" | "overrides" | "partial" | "readonly" | "shadows" | "static"
        | "widening" | "withevents" | "writeonly" | "async" | "iterator" => Role::Modifier,
        "alias" | "const" | "custom" | "declare" | "dim" | "erase" | "get" | "handles" | "lib"
        | "operator" | "preserve" | "redim" | "set" => Role::Storage,
        "addhandler" | "await" | "case" | "catch" | "continue" | "do" | "each" | "else"
        | "elseif" | "end" | "error" | "exit" | "finally" | "for" | "from" | "if" | "in"
        | "let" | "loop" | "next" | "on" | "raiseevent" | "removehandler" | "resume" | "return"
        | "select" | "step" | "stop" | "synclock" | "then" | "throw" | "to" | "try" | "until"
        | "using" | "when" | "while" | "with" | "yield" => Role::Control,
        _ => return None,
    };
    Some((role, Expression))
}

pub(super) fn intrinsic(word: &str) -> bool {
    matches!(
        word,
        "cbool"
            | "cbyte"
            | "cchar"
            | "cdate"
            | "cdbl"
            | "cdec"
            | "cint"
            | "clng"
            | "cobj"
            | "csbyte"
            | "cshort"
            | "csng"
            | "cstr"
            | "ctype"
            | "cuint"
            | "culng"
            | "cushort"
            | "directcast"
            | "gettype"
            | "nameof"
            | "trycast"
            | "asc"
            | "chr"
            | "dateadd"
            | "datediff"
            | "datepart"
            | "dateserial"
            | "datevalue"
            | "day"
            | "formatcurrency"
            | "formatdatetime"
            | "formatnumber"
            | "formatpercent"
            | "hex"
            | "hour"
            | "inputbox"
            | "instr"
            | "instrrev"
            | "int"
            | "fix"
            | "isarray"
            | "isdate"
            | "isnumeric"
            | "isobject"
            | "join"
            | "lbound"
            | "lcase"
            | "left"
            | "len"
            | "ltrim"
            | "rtrim"
            | "trim"
            | "mid"
            | "minute"
            | "month"
            | "monthname"
            | "msgbox"
            | "oct"
            | "right"
            | "rnd"
            | "second"
            | "sgn"
            | "space"
            | "split"
            | "strcomp"
            | "strreverse"
            | "timeserial"
            | "timevalue"
            | "typename"
            | "ubound"
            | "ucase"
            | "vartype"
            | "weekday"
            | "weekdayname"
            | "year"
    )
}
