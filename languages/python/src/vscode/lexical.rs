//! Lexical TextMate leaves from original Ruff tokens.

use super::{Scopes, scopes};
use ruff_python_ast::token::TokenKind;

pub(super) fn classify(kind: TokenKind, text: &str) -> Scopes {
    use TokenKind as T;
    match kind {
        T::Identifier => identifier(text),
        T::Type => scopes!("support.type.python"),
        T::Lazy => scopes!(),
        T::True | T::False | T::None => scopes!("constant.language.python"),
        T::Ellipsis => scopes!("constant.other.ellipsis.python"),
        T::Def => scopes!("storage.type.function.python"),
        T::Class => scopes!("storage.type.class.python"),
        T::Global | T::Nonlocal => scopes!("storage.modifier.declaration.python"),
        T::Import => scopes!("keyword.control.import.python"),
        T::And | T::Or | T::Not | T::In | T::Is => scopes!("keyword.operator.logical.python"),
        T::Equal
        | T::ColonEqual
        | T::PlusEqual
        | T::MinusEqual
        | T::StarEqual
        | T::SlashEqual
        | T::DoubleSlashEqual
        | T::PercentEqual
        | T::DoubleStarEqual
        | T::LeftShiftEqual
        | T::RightShiftEqual
        | T::AmperEqual
        | T::VbarEqual
        | T::CircumflexEqual
        | T::AtEqual => scopes!("keyword.operator.assignment.python"),
        T::Plus
        | T::Minus
        | T::Star
        | T::DoubleStar
        | T::Slash
        | T::DoubleSlash
        | T::Percent
        | T::At => scopes!("keyword.operator.arithmetic.python"),
        T::LeftShift | T::RightShift | T::Amper | T::Vbar | T::CircumFlex | T::Tilde => {
            scopes!("keyword.operator.bitwise.python")
        }
        T::EqEqual | T::NotEqual | T::Less | T::Greater | T::LessEqual | T::GreaterEqual => {
            scopes!("keyword.operator.comparison.python")
        }
        T::Lpar => scopes!("punctuation.parenthesis.begin.python"),
        T::Rpar => scopes!("punctuation.parenthesis.end.python"),
        T::Lsqb => scopes!("punctuation.definition.list.begin.python"),
        T::Rsqb => scopes!("punctuation.definition.list.end.python"),
        T::Lbrace => scopes!("punctuation.definition.dict.begin.python"),
        T::Rbrace => scopes!("punctuation.definition.dict.end.python"),
        T::Comma => scopes!("punctuation.separator.element.python"),
        T::Colon => scopes!("punctuation.separator.colon.python"),
        T::Dot => scopes!("punctuation.separator.period.python"),
        T::Rarrow => scopes!("invalid.illegal.annotation.python"),
        _ if kind.is_keyword() => scopes!("keyword.control.flow.python"),
        _ => scopes!(),
    }
}

pub(super) fn identifier(name: &str) -> Scopes {
    if matches!(name, "NotImplemented" | "Ellipsis") {
        return scopes!("constant.language.python");
    }
    if builtin_function(name) {
        return scopes!("support.function.builtin.python");
    }
    if builtin_type(name) {
        return scopes!("support.type.python");
    }
    if builtin_exception(name) {
        return scopes!("support.type.exception.python");
    }
    if magic_function(name) {
        return scopes!("support.function.magic.python");
    }
    if magic_variable(name) {
        return scopes!("support.variable.magic.python");
    }
    if matches!(name, "self") {
        return scopes!("variable.language.special.self.python");
    }
    if matches!(name, "cls") {
        return scopes!("variable.language.special.cls.python");
    }
    if caps(name) {
        return scopes!("constant.other.caps.python");
    }
    scopes!()
}

pub(super) fn member(name: &str) -> Scopes {
    if magic_function(name) {
        scopes!("support.function.magic.python")
    } else if magic_variable(name) {
        scopes!("support.variable.magic.python")
    } else if caps(name) {
        scopes!("constant.other.caps.python")
    } else {
        scopes!("meta.attribute.python")
    }
}

pub(super) fn callable(name: &str, member: bool, generic: Scopes) -> Scopes {
    let scopes = if member {
        if magic_function(name) {
            scopes!("support.function.magic.python")
        } else if magic_variable(name) {
            scopes!("support.variable.magic.python")
        } else {
            scopes!()
        }
    } else {
        identifier(name)
    };
    if scopes.is_empty() || scopes == scopes!("constant.other.caps.python") {
        generic
    } else {
        scopes
    }
}

fn caps(name: &str) -> bool {
    let mut chars = name.trim_start_matches('_').chars();
    if !chars.next().is_some_and(char::is_uppercase) {
        return false;
    }
    for c in chars.by_ref() {
        if c.is_uppercase() {
            return chars
                .take_while(|&c| c != '_')
                .all(|c| c.is_uppercase() || c.is_numeric());
        }
        if c != '_' && !c.is_numeric() {
            return false;
        }
    }
    false
}

fn builtin_type(name: &str) -> bool {
    matches!(
        name,
        "bool"
            | "bytearray"
            | "bytes"
            | "classmethod"
            | "complex"
            | "dict"
            | "float"
            | "frozenset"
            | "int"
            | "list"
            | "object"
            | "property"
            | "set"
            | "slice"
            | "staticmethod"
            | "str"
            | "tuple"
            | "type"
            | "super"
    )
}

fn builtin_function(name: &str) -> bool {
    matches!(
        name,
        "__import__"
            | "abs"
            | "aiter"
            | "all"
            | "any"
            | "anext"
            | "ascii"
            | "bin"
            | "breakpoint"
            | "callable"
            | "chr"
            | "compile"
            | "copyright"
            | "credits"
            | "delattr"
            | "dir"
            | "divmod"
            | "enumerate"
            | "eval"
            | "exec"
            | "exit"
            | "filter"
            | "format"
            | "getattr"
            | "globals"
            | "hasattr"
            | "hash"
            | "help"
            | "hex"
            | "id"
            | "input"
            | "isinstance"
            | "issubclass"
            | "iter"
            | "len"
            | "license"
            | "locals"
            | "map"
            | "max"
            | "memoryview"
            | "min"
            | "next"
            | "oct"
            | "open"
            | "ord"
            | "pow"
            | "print"
            | "quit"
            | "range"
            | "reload"
            | "repr"
            | "reversed"
            | "round"
            | "setattr"
            | "sorted"
            | "sum"
            | "vars"
            | "zip"
    )
}

fn builtin_exception(name: &str) -> bool {
    if matches!(
        name,
        "SystemExit"
            | "StopIteration"
            | "StopAsyncIteration"
            | "KeyboardInterrupt"
            | "GeneratorExit"
            | "Exception"
            | "BaseException"
    ) {
        return true;
    }
    if let Some(prefix) = name.strip_suffix("Warning") {
        return matches!(
            prefix,
            "" | "Deprecation"
                | "PendingDeprecation"
                | "Runtime"
                | "Syntax"
                | "User"
                | "Future"
                | "Import"
                | "Unicode"
                | "Bytes"
                | "Resource"
        );
    }
    name.strip_suffix("Error").is_some_and(|prefix| {
        matches!(
            prefix,
            "Arithmetic"
                | "Assertion"
                | "Attribute"
                | "Buffer"
                | "BlockingIO"
                | "BrokenPipe"
                | "ChildProcess"
                | "Connection"
                | "ConnectionAborted"
                | "ConnectionRefused"
                | "ConnectionReset"
                | "EOF"
                | "Environment"
                | "FileExists"
                | "FileNotFound"
                | "FloatingPoint"
                | "IO"
                | "Import"
                | "Indentation"
                | "Index"
                | "Interrupted"
                | "IsADirectory"
                | "NotADirectory"
                | "Permission"
                | "ProcessLookup"
                | "Timeout"
                | "Key"
                | "Lookup"
                | "Memory"
                | "Name"
                | "NotImplemented"
                | "OS"
                | "Overflow"
                | "Reference"
                | "Runtime"
                | "Recursion"
                | "Syntax"
                | "System"
                | "Tab"
                | "Type"
                | "UnboundLocal"
                | "Unicode"
                | "UnicodeEncode"
                | "UnicodeDecode"
                | "UnicodeTranslate"
                | "Value"
                | "Windows"
                | "ZeroDivision"
                | "ModuleNotFound"
        )
    })
}

fn magic_variable(name: &str) -> bool {
    let Some(name) = name
        .strip_prefix("__")
        .and_then(|name| name.strip_suffix("__"))
    else {
        return false;
    };
    matches!(
        name,
        "all"
            | "annotations"
            | "bases"
            | "builtins"
            | "class"
            | "closure"
            | "code"
            | "debug"
            | "defaults"
            | "dict"
            | "doc"
            | "file"
            | "func"
            | "globals"
            | "kwdefaults"
            | "match_args"
            | "members"
            | "metaclass"
            | "methods"
            | "module"
            | "mro"
            | "mro_entries"
            | "name"
            | "qualname"
            | "post_init"
            | "self"
            | "signature"
            | "slots"
            | "subclasses"
            | "version"
            | "weakref"
            | "wrapped"
            | "classcell"
            | "spec"
            | "path"
            | "package"
            | "future"
            | "traceback"
    )
}

fn magic_function(name: &str) -> bool {
    let Some(name) = name
        .strip_prefix("__")
        .and_then(|name| name.strip_suffix("__"))
    else {
        return false;
    };
    matches!(
        name,
        "abs"
            | "add"
            | "aenter"
            | "aexit"
            | "aiter"
            | "and"
            | "anext"
            | "await"
            | "bool"
            | "call"
            | "ceil"
            | "class_getitem"
            | "cmp"
            | "coerce"
            | "complex"
            | "contains"
            | "copy"
            | "deepcopy"
            | "del"
            | "delattr"
            | "delete"
            | "delitem"
            | "delslice"
            | "dir"
            | "div"
            | "divmod"
            | "enter"
            | "eq"
            | "exit"
            | "float"
            | "floor"
            | "floordiv"
            | "format"
            | "ge"
            | "get"
            | "getattr"
            | "getattribute"
            | "getinitargs"
            | "getitem"
            | "getnewargs"
            | "getslice"
            | "getstate"
            | "gt"
            | "hash"
            | "hex"
            | "iadd"
            | "iand"
            | "idiv"
            | "ifloordiv"
            | "ilshift"
            | "imod"
            | "imul"
            | "index"
            | "init"
            | "instancecheck"
            | "int"
            | "invert"
            | "ior"
            | "ipow"
            | "irshift"
            | "isub"
            | "iter"
            | "itruediv"
            | "ixor"
            | "le"
            | "len"
            | "long"
            | "lshift"
            | "lt"
            | "missing"
            | "mod"
            | "mul"
            | "ne"
            | "neg"
            | "new"
            | "next"
            | "nonzero"
            | "oct"
            | "or"
            | "pos"
            | "pow"
            | "radd"
            | "rand"
            | "rdiv"
            | "rdivmod"
            | "reduce"
            | "reduce_ex"
            | "repr"
            | "reversed"
            | "rfloordiv"
            | "rlshift"
            | "rmod"
            | "rmul"
            | "ror"
            | "round"
            | "rpow"
            | "rrshift"
            | "rshift"
            | "rsub"
            | "rtruediv"
            | "rxor"
            | "set"
            | "setattr"
            | "setitem"
            | "set_name"
            | "setslice"
            | "setstate"
            | "sizeof"
            | "str"
            | "sub"
            | "subclasscheck"
            | "truediv"
            | "trunc"
            | "unicode"
            | "xor"
            | "matmul"
            | "rmatmul"
            | "imatmul"
            | "init_subclass"
            | "fspath"
            | "bytes"
            | "prepare"
            | "length_hint"
    )
}
